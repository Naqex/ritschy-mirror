[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$TargetName,
    [switch]$Play
)

$ErrorActionPreference = 'Stop'

# This probe selects only its own playback stream; it never changes the system default.
if (-not ('MirrorHdmiAudioDiagnostic.Probe' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace MirrorHdmiAudioDiagnostic {
    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
    class EnumeratorClass {}
    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface Enumerator {
        [PreserveSig] int EnumAudioEndpoints(int flow, uint states, out IntPtr devices);
        [PreserveSig] int GetDefaultAudioEndpoint(int flow, int role, out IntPtr device);
        [PreserveSig] int GetDevice([MarshalAs(UnmanagedType.LPWStr)] string id, out Device device);
    }
    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface Device {
        [PreserveSig] int Activate(ref Guid iid, uint context, IntPtr parameters,
            [MarshalAs(UnmanagedType.IUnknown)] out object result);
    }
    [ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface EndpointVolume {
        [PreserveSig] int RegisterControlChangeNotify(IntPtr callback);
        [PreserveSig] int UnregisterControlChangeNotify(IntPtr callback);
        [PreserveSig] int GetChannelCount(out uint count);
        [PreserveSig] int SetMasterVolumeLevel(float value, IntPtr context);
        [PreserveSig] int SetMasterVolumeLevelScalar(float value, IntPtr context);
        [PreserveSig] int GetMasterVolumeLevel(out float value);
        [PreserveSig] int GetMasterVolumeLevelScalar(out float value);
        [PreserveSig] int SetChannelVolumeLevel(uint channel, float value, IntPtr context);
        [PreserveSig] int SetChannelVolumeLevelScalar(uint channel, float value, IntPtr context);
        [PreserveSig] int GetChannelVolumeLevel(uint channel, out float value);
        [PreserveSig] int GetChannelVolumeLevelScalar(uint channel, out float value);
        [PreserveSig] int SetMute([MarshalAs(UnmanagedType.Bool)] bool mute, IntPtr context);
        [PreserveSig] int GetMute([MarshalAs(UnmanagedType.Bool)] out bool mute);
    }
    [ComImport, Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface Meter {
        [PreserveSig] int GetPeakValue(out float peak);
    }
    public sealed class Status {
        public float VolumePercent;
        public bool Muted;
        public float Peak;
    }
    public sealed class Probe : IDisposable {
        Enumerator enumerator;
        Device device;
        EndpointVolume volume;
        Meter meter;
        public Probe(string id) {
            try {
                enumerator = (Enumerator)new EnumeratorClass();
                Marshal.ThrowExceptionForHR(enumerator.GetDevice(id, out device));
                var volumeId = new Guid("5CDF2C82-841E-4546-9722-0CF74078229A");
                object volumeObject;
                Marshal.ThrowExceptionForHR(device.Activate(ref volumeId, 23, IntPtr.Zero, out volumeObject));
                volume = (EndpointVolume)volumeObject;
                var meterId = new Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064");
                object meterObject;
                Marshal.ThrowExceptionForHR(device.Activate(ref meterId, 23, IntPtr.Zero, out meterObject));
                meter = (Meter)meterObject;
            } catch { Dispose(); throw; }
        }
        public Status Read() {
            float level, peak;
            bool muted;
            Marshal.ThrowExceptionForHR(volume.GetMasterVolumeLevelScalar(out level));
            Marshal.ThrowExceptionForHR(volume.GetMute(out muted));
            Marshal.ThrowExceptionForHR(meter.GetPeakValue(out peak));
            return new Status { VolumePercent = level * 100, Muted = muted, Peak = peak };
        }
        public void Dispose() {
            if (meter != null) { Marshal.ReleaseComObject(meter); meter = null; }
            if (volume != null) { Marshal.ReleaseComObject(volume); volume = null; }
            if (device != null) { Marshal.ReleaseComObject(device); device = null; }
            if (enumerator != null) { Marshal.ReleaseComObject(enumerator); enumerator = null; }
        }
    }
}
'@
}

$endpoints = @(Get-PnpDevice -PresentOnly -Class AudioEndpoint |
    Where-Object { $_.FriendlyName -eq $TargetName -and $_.Status -eq 'OK' })
if ($endpoints.Count -ne 1) { throw 'Expected exactly one present, healthy target endpoint.' }
$endpointId = $endpoints[0].InstanceId -replace '^SWD\\MMDEVAPI\\', ''
$probe = [MirrorHdmiAudioDiagnostic.Probe]::new($endpointId)
$voice = $null
$tokens = $null
$selectedToken = $null
try {
    $before = $probe.Read()
    $voice = New-Object -ComObject SAPI.SpVoice
    $defaultBefore = $voice.AudioOutput.GetDescription()
    $tokens = $voice.GetAudioOutputs()
    $matches = 0
    for ($index = 0; $index -lt $tokens.Count; $index++) {
        $token = $tokens.Item($index)
        if ($token.GetDescription() -eq $TargetName) {
            $selectedToken = $token
            $matches++
        } else {
            [void][Runtime.InteropServices.Marshal]::ReleaseComObject($token)
        }
    }
    if ($matches -ne 1) { throw 'Expected exactly one speech output matching the target.' }
    $voice.AudioOutput = $selectedToken
    $peak = 0.0
    $samples = 0
    $elapsedMs = 0
    if ($Play) {
        if ($before.Muted -or $before.VolumePercent -le 0) { throw 'Target is muted or at zero volume; no settings changed.' }
        $voice.Volume = 45
        $voice.Rate = -1
        $timer = [Diagnostics.Stopwatch]::StartNew()
        [void]$voice.Speak(('HDMI audio test. One, two, three. ' * 3), 1)
        do {
            $done = $voice.WaitUntilDone(50)
            $peak = [Math]::Max($peak, $probe.Read().Peak)
            $samples++
            if ($timer.Elapsed.TotalSeconds -gt 45) { throw 'Speech timeout.' }
        } while (-not $done)
        $elapsedMs = $timer.ElapsedMilliseconds
    }
    $defaultCheck = New-Object -ComObject SAPI.SpVoice
    try { $defaultAfter = $defaultCheck.AudioOutput.GetDescription() }
    finally { [void][Runtime.InteropServices.Marshal]::ReleaseComObject($defaultCheck) }
    [PSCustomObject]@{
        Target = $TargetName
        VolumePercent = $before.VolumePercent
        Muted = $before.Muted
        PlaybackRequested = [bool]$Play
        MaxSenderPeak = $peak
        MeterSamples = $samples
        PlaybackElapsedMs = $elapsedMs
        DefaultBefore = $defaultBefore
        DefaultAfter = $defaultAfter
        ReceiverStatus = 'Requires separate receiver observation; sender meter is not HDMI delivery proof.'
    } | ConvertTo-Json
} finally {
    if ($voice) {
        if ($Play) { [void]$voice.Speak('', 3) }
        [void][Runtime.InteropServices.Marshal]::ReleaseComObject($voice)
    }
    if ($selectedToken) { [void][Runtime.InteropServices.Marshal]::ReleaseComObject($selectedToken) }
    if ($tokens) { [void][Runtime.InteropServices.Marshal]::ReleaseComObject($tokens) }
    $probe.Dispose()
}
