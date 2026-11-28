# Upstream Audit — RitschyMirror (`d9ca2cf`, v1.3.2)

- **Baseline Commit:** `d9ca2cf` (`v1.3.2`)
- **Scope:** Full-repository static & metadata audit of all C#, HLSL, Win32/DXGI/D3D11/WGC interop, HTML/JS, build/installer scripts, manifests, configs, and documentation (`MirrorEngine.cs`, `Capture.cs`, `WindowCapture.cs`, `ICaptureSource.cs`, `Renderer.cs`, `Shaders.cs`, `Win32Window.cs`, `WindowEnum.cs`, `MonitorNames.cs`, `MirrorConfig.cs`, `SettingsForm.cs`, `TrayContext.cs`, `ControlAgent.cs`, `AppSettings.cs`, `Program.cs`, `UpdateCheck.cs`, `AppIcon.cs`, `AppInfo.cs`, `MirrorTool.csproj`, `publish.ps1`, `install.ps1`, `installer/RitschyMirror.iss`, `installer/build_installer.ps1`, `installer/default_config/mirror_config.json`, `web/dock.html`, `app.manifest`, `mirror_config.json`, `README.md`, `CHANGELOG.md`, `ROADMAP.md`, `docs/ARCHITECTURE.md`).
- **Verification Environment Notes:** All file paths, line ranges, and code excerpts below were verified directly against the baseline `d9ca2cf` workspace. Vortice.Windows (`3.6.2`) method return types (`SharpGen.Runtime.Result` vs throwing wrappers) were verified directly by inspecting the cached `Vortice.DXGI.dll`, `Vortice.Direct3D11.dll`, and `Vortice.D3DCompiler.dll` assemblies via `dotnet fsi` (`.NET 9.0.321`). Runtime behavior noted from static inspection is explicitly distinguished from directly observed tool output.

---

## 1. Executive Summary & Topic Coverage Matrix

### Severity Breakdown
- **P0 (8 findings):** Correctness, security, crash/leak, or major CPU/GPU blocker.
- **P1 (10 findings):** Significant reliability, frame-pacing/latency, color-pipeline, or Windows interop defect.
- **P2 (7 findings):** Usability, hot-path allocations, config/packaging drift, maintainability.
- **P3 (2 findings):** Optional hardening and cleanup.

### Mandatory Topic Coverage & Verified Clean Observations

| Topic | Status / Verdict | Findings / Evidence |
|---|---|---|
| Capture acquisition & frame release lifecycle | **Defects found** | [P0-01](#p0-01), [P1-03](#p1-03), [P1-04](#p1-04). Positive: `DuplicationCapture.TryAcquire` calls `ReleaseFrame()` in `finally` (`Capture.cs:88-92`) and skips `ReleaseFrame()` on `WaitTimeout` (`Capture.cs:77-78`). |
| GPU-to-GPU texture copies | **Defects found** | [P1-02](#p1-02), [P1-03](#p1-03). Both capture paths execute `ctx.CopyResource(_copyTex!, tex)` per frame (`Capture.cs:85`, `WindowCapture.cs:118`); cross-adapter `monitor` mode triggers an extra DWM cross-GPU blit. |
| GPU-to-CPU readbacks | **Verified clean (none in frame path)** | No `Staging` texture, `Map()`, or GPU-to-CPU frame readback exists in `Capture.cs`, `WindowCapture.cs`, `Renderer.cs`, or `MirrorEngine.cs`. Only `GetFramePointerShape` reads cursor bitmap bytes (`Capture.cs:136`) and uploads via `CreateTexture2D` (`Capture.cs:194`). |
| Duplicate frame rendering | **Defect found** | [P0-01](#p0-01). `MirrorEngine.cs:415` ignores `TryAcquire()`'s `bool` return value and renders + presents stale `_srv` on every timeout / idle loop iteration. |
| Render scheduling & unnecessary wakeups | **Defects found** | [P0-01](#p0-01), [P2-02](#p2-02). `WindowCapture.TryAcquire` ignores `timeoutMs` (`WindowCapture.cs:102-111`), creating a 100% CPU busy-loop when `Srv == null` or `vsync == false`. |
| Present queue depth & swap chain flags | **Defects found** | [P0-02](#p0-02), [P1-01](#p1-01). `BufferCount = 2`, `FlipDiscard`, `Flags = SwapChainFlags.None`; missing `FrameLatencyWaitableObject`, `SetMaximumFrameLatency(1)`, and `AllowTearing`. |
| Fullscreen vs borderless & DWM overhead | **Defects found** | [P0-03](#p0-03), [P1-02](#p1-02), [P1-07](#p1-07). `TrySetExclusiveFullscreen` ignores failed `Result` and disables fallback; `WS_EX_TOPMOST` covers target display unconditionally. |
| GPU synchronization / stalls | **Defects found** | [P1-01](#p1-01), [P1-04](#p1-04). Unpaced `TryAcquire(..., 16)` + blocking `Present(1)` can double-wait (~32 ms) on partial frame cadences; no waitable swapchain object. |
| Allocations in hot path & GC pauses | **Defects found** | [P2-01](#p2-01), [P1-08](#p1-08). Per-frame `QueryInterface<ID3D11Texture2D>`, `Direct3D11CaptureFrame` / `IDirect3DSurface` / `IDirect3DDxgiInterfaceAccess` RCW churn, `ToLowerInvariant()`, `Marshal.PtrToStructure` in `WH_MOUSE_LL`, cursor texture reallocation, 1 Hz tray string formatting. |
| Shader compilation & resource caching | **Defects found** | [P2-04](#p2-04). Runtime HLSL compilation (`D3DCompiler.Compile`) on every `Renderer` construction; no bytecode caching; compiler warning blobs (`vsErr`, `psErr`, `pcErr`) not disposed. |
| HDR detection & color-space handling | **Defects found** | [P1-05](#p1-05), [P1-10](#p1-10). `WindowCapture` reads monitor HDR state once at start (no `RefreshSourceState`, fails if minimized at startup); `max(col, 0)` clips wide-gamut scRGB negative channels; `OutputIsHdr` hardcoded `0` with no `SetColorSpace1`; `RgbFullG10NoneP709` alone may misclassify Win11 ACM SDR. |
| SDR gamma & transfer-function correctness (v1.3.2) | **v1.3.2 fix verified; edge bugs remain** | v1.3.2 (`Shaders.cs:98-109`, `Renderer.cs:126, 242-247`) correctly fixes the double-gamma bug (`SrcIsLinear = 1`, `SrcScale = 1f`, `SrcPeak = 1f` skips tonemapping for SDR). Remaining edge bug: `pow(max(col, 1e-6), 1/Gamma)` lifts pure black when `Gamma > 1` ([P1-05](#p1-05)). |
| Tone-mapping algorithms | **Defect found** | [P1-05](#p1-05). `TmBt2390` (`Shaders.cs:78-84`) is actually Extended Reinhard on luminance (`L*(1+L/wp^2)/(1+L)`), compressing `1.0` paperwhite to `~0.52`; `TmAces` ignores `wp` (`SrcPeak`). |
| Display identification | **Defects found** | [P1-10](#p1-10), [P2-06](#p2-06), [P2-07](#p2-07). CCD `QueryDisplayConfig` lacks `ERROR_INSUFFICIENT_BUFFER` retry and overwrites duplicate clone GDI names; `dock.html` diverges from `MirrorEngine.ResolveSelection` on disconnected displays. |
| Device-loss recovery | **Defects found** | [P0-02](#p0-02), [P0-08](#p0-08), [P1-04](#p1-04). `Present` ignores `DXGI_ERROR_DEVICE_REMOVED`/`RESET`; `RenderThreadMain` treats permanent setup errors as transient `Lost` for 19.75 s; `WindowCapture` `Recreate` mutates `_poolW/_poolH` before succeeding. |
| COM lifetime & threading | **Defects found** | [P0-08](#p0-08), [P1-06](#p1-06), [P1-07](#p1-07), [P1-08](#p1-08). `RunSession` lacks `try/finally` around setup COM objects; `Stop()` nulls `_thread` after 4 s timeout while thread can still be alive; `WindowCapture` leaks `_d3dDevice` on ctor failure and never unsubscribes `_item.Closed`. |
| Config polling | **Defects found** | [P0-05](#p0-05), [P2-02](#p2-02). Non-atomic `File.WriteAllText` vs `MirrorConfig.Load` race resets live config to defaults; `MergePatch` wipes config on transient parse/IO failure; polling tied to frame count rather than elapsed time. |
| Mouse-hook overhead | **v1.2.1 thread isolation verified; bugs remain** | [P1-08](#p1-08). Dedicated `MirrorMouseHook` thread avoids vsync throttling (`Win32Window.cs:124-146`), but `SetCursorPos` clamps outside virtual desktop back into `_blockRect`, thread queue sync is missing before `PostThreadMessage`, hook failure is silent, and `PtrToStructure` runs per mouse event. |
| HTTP control server & web dock | **Defects found** | [P0-04](#p0-04), [P0-05](#p0-05), [P0-06](#p0-06), [P1-06](#p1-06), [P2-06](#p2-06). Zero auth/CSRF, `GET` mutates state (`/start`, `/stop`, `/restart`), unbounded POST read, `Stop()` stalls HTTP thread up to 4 s, `dock.html` ignores `st.error` and freezes controls after initial load. |
| Logging & error handling | **Defects found** | [P0-06](#p0-06), [P2-05](#p2-05). Unsynchronized `File.AppendAllText` with no rotation; >30 empty `catch { }` blocks; no global unhandled exception handler in `Program.cs`. |
| Security, updater & dependencies | **Defects found** | [P0-04](#p0-04), [P1-09](#p1-09), [P2-07](#p2-07), [P3-01](#p3-01). No auth/URL-validation on `OpenUrl`; `async void CheckForUpdates` crashes on closed `SettingsForm`; `install.ps1` vs `RitschyMirror.iss` path/autostart divergence and unquoted `$env:USERNAME`. |

---

## 2. CRITICAL Investigation: Why Starting the Application Appears to Do Nothing

Running the compiled `RitschyMirror.exe` (via Explorer double-click, Start Menu shortcut `RitschyMirror`, terminal, or login autostart) can **appear to do nothing at all** due to seven interacting mechanisms verified in the code:

### 2.1 Silent Tray-Only Startup with `AutostartMirror = false` (Normal First-Run Path)
- `MirrorTool.csproj:4` sets `<OutputType>WinExe</OutputType>`, so no console window or stdout/stderr is attached.
- `Program.Main()` (`Program.cs:33`) executes `Application.Run(new TrayContext(Environment.GetCommandLineArgs()))`.
- `TrayContext` (`TrayContext.cs:42`) calls `AppSettings.Load(_appSettingsPath)`. Neither `MirrorTool.csproj` nor `installer/RitschyMirror.iss` ships `app_settings.json`, so `AppSettings.Load` catches `FileNotFoundException` (`AppSettings.cs:30-31`) and returns defaults with `AutostartMirror = false` (`AppSettings.cs:18`).
- Because `AutostartMirror` is `false`, `TrayContext.cs:88-93` skips starting `MirrorEngine`.
- `TrayContext.cs:102` only opens `SettingsForm` if `--settings` was passed on the command line (the Start Menu `"RitschyMirror"` and desktop shortcuts in `installer/RitschyMirror.iss:76,79` and `install.ps1:43,47` do **not** pass `--settings`).
- **Observed UX:** Zero main window, zero settings window, zero mirror output, and zero toast/balloon notification. Only a `NotifyIcon` (`TrayContext.cs:57-63`) is created, which Windows 10/11 places inside the hidden system tray overflow (`^`) by default. From a shell, the process detaches immediately and returns the prompt.

### 2.2 Single-Instance Mutex Exits Silently When Signalling Fails or Window Is Minimized/Backgrounded
- `Program.cs:20-25`:
  ```csharp
  using var mutex = new Mutex(initiallyOwned: true, MutexName, out bool createdNew);
  if (!createdNew)
  {
      try { EventWaitHandle.OpenExisting(ShowSettingsEvent).Set(); } catch { }
      return;
  }
  ```
- If a prior instance is already running (even invisibly in tray overflow, or hung), launching `RitschyMirror.exe` hits `createdNew == false` and exits immediately.
- **Silent failure modes:**
  1. **Elevation / ACL mismatch:** If instance 1 runs elevated (or under another integrity level) and creates `"RitschyMirror.ShowSettings.Event"` with default creator DACL, an unelevated second launch gets `UnauthorizedAccessException` in `EventWaitHandle.OpenExisting`, swallowed by `catch { }` (`Program.cs:23`), and exits silently.
  2. **Race or failed event creation:** If instance 1 failed to create `_showEvent` (`TrayContext.cs:68-75` swallows exceptions in `catch { }`) or is still initializing before line 70 or hung on the UI thread (e.g., blocked inside `_engine.Stop()`'s `Join(4000)`), `OpenExisting().Set()` throws or goes unserviced and instance 2 exits silently.
  3. **Minimized / non-foreground `SettingsForm`:** Even when `Set()` succeeds, `TrayContext.OpenSettings()` (`TrayContext.cs:154`) calls `_settings.Activate()` without restoring `FormWindowState.Minimized` to `Normal`, and `Program.cs:23` never calls `AllowSetForegroundWindow` before signalling, so Windows focus-stealing prevention can keep the window behind active windows.

### 2.3 Asynchronous Startup/Render Failures Are Swallowed From UI Visibility (`LastError` Ignored)
- `MirrorEngine.Start()` (`MirrorEngine.cs:63-74`) spawns a background thread (`MirrorRender`) and returns immediately (`void`).
- Neither `TrayContext.RefreshUi()` (`TrayContext.cs:170-181`) nor `SettingsForm` (`SettingsForm.cs`) nor `web/dock.html:247-272` ever inspects or displays `MirrorEngine.LastError`!
  - `TrayContext.RefreshUi()` only swaps the green/red icon and tooltip `"RitschyMirror — idle"` / `"läuft"`.
  - `SettingsForm` has no status indicator, no running badge, and no error banner. Clicking `"Start / Stop"` when the render thread aborts produces zero feedback.
  - `TrayContext` autostart (`TrayContext.cs:88-93`) logs `"Autostart-Mirror übersprungen: " + err` only to `mirror.log` without showing a tray balloon.
  - `ControlAgent` `/start` (`ControlAgent.cs:126-129`) bypasses `Preflight()` and returns `StatusObject()` before the async thread fails.

### 2.4 `MirrorEngine.Preflight()` Blind Spots (`capture_mode == "window"`) & Config Drift
- `MirrorEngine.Preflight()` (`MirrorEngine.cs:130-141`) checks **only** monitor source and target (`SourceKey`/`SourceLabel`/`SourceDisplay` and `TargetKey`/`TargetLabel`/`TargetDisplay`), completely ignoring `cfg.CaptureMode == "window"`:
  - If `capture_mode == "window"` and `window_exe`/`window_title` are empty (the default in `installer/default_config/mirror_config.json:22-23`) or the target app is closed, `Preflight()` returns `null` (success!).
  - `MirrorEngine.Start()` then spawns `RunSession()`, hits `WindowEnum.Resolve` (`MirrorEngine.cs:283-291`), gets `SessionResult.Fatal` (`"Kein Fenster ausgewählt"` or `"Fenster '...' nicht gefunden"`), exits the thread, and the UI stays silently idle.
  - Conversely, if `capture_mode == "window"` and the user's *old* `source_key` monitor is unplugged while `target_key` IS connected, `Preflight()` wrongly blocks startup (`MirrorEngine.cs:136`).
- **Default `mirror_config.json` mismatch:** Both `mirror_config.json:19-21` and `installer/default_config/mirror_config.json:24-26` default to `"source_display": 0, "target_display": 0, "output_mode": "windowed"`. If switched to `borderless` or `fullscreen_block` on a single-monitor setup or before picking a second monitor, display 0 mirrors itself under a `WS_EX_TOPMOST` fullscreen window and (`fullscreen_block`) locks the mouse out of the primary screen.

### 2.5 Unhandled Pre-Loop Exceptions & Silent `catch {}` Blocks
- `Program.cs` registers no `Application.ThreadException` or `AppDomain.CurrentDomain.UnhandledException` handler. Any exception inside `TrayContext` constructor (e.g., `AppIcon.LoadStatus` failure, `NotifyIcon` shell failure, corrupt resource) kills the `WinExe` process with zero log output in `mirror.log`.
- `MirrorEngine.EnumerateDisplays()` (`MirrorEngine.cs:500-542`) catches **all** exceptions (`line 539`) and returns an empty list, hiding the actual DXGI/COM failure behind `"Keine Displays gefunden"`.
- `RenderThreadMain()` (`MirrorEngine.cs:165-172`) treats **every** exception thrown in `RunSession()` setup (e.g., `DuplicateOutput1` returning `DXGI_ERROR_UNSUPPORTED`/`E_ACCESSDENIED`, `CreateItemForWindow` throwing `UnauthorizedAccessException` for an elevated window, missing `d3dcompiler_47.dll`, or `CreateSwapChainForHwnd` failure) as transient `SessionResult.Lost`, retrying 8 times over **19.75 seconds** (`250+500+1000+2000+4000+4000+4000+4000 ms` — note `MirrorEngine.cs:188` shifts at most `1 << 4 = 16`, capping backoff at `4000 ms` despite the `"max 5 s"` comment on line 187) before silently stopping with an error the UI never shows.

### 2.6 Rendering Failure / Blank Window / Zero-Frame Spin
- `Win32Window` (`Win32Window.cs:59, 77`) calls `ShowWindow(Hwnd, SW_SHOW)` with `hbrBackground = IntPtr.Zero` before `Renderer` clears or presents frame 0.
- `MirrorEngine.cs:431-436` skips both `renderer.Render` and `renderer.Present` while `capture.Srv == null`. In `WindowCapture` mode (minimized or static window before first frame), `TryAcquire` returns `false` in 0 ms -> the window stays unrendered/blank while the thread spins at 100% CPU.
- `Renderer.Present` (`Renderer.cs:249`) ignores `SharpGen.Runtime.Result`, so `DXGI_ERROR_DEVICE_REMOVED`, `DXGI_ERROR_DEVICE_RESET`, and `DXGI_STATUS_OCCLUDED` produce no error, no reinit, and no log entry while `framesRendered++` keeps incrementing.

---

## 3. Detailed Technical Findings

---

### P0 Findings

#### <a id="p0-01"></a>P0-01: `MirrorEngine` Discards `TryAcquire()` Return Value & `WindowCapture.TryAcquire` Ignores `timeoutMs` — 100% CPU Spin and Unconditional Duplicate-Frame Rendering

- **Severity:** P0 (Major performance blocker / CPU+GPU saturation)
- **Locations:**
  - `MirrorEngine.cs:415-436`
  - `WindowCapture.cs:102-130`
  - `Capture.cs:72-94`
  - `ICaptureSource.cs:49`
- **Relevant Code:**
  ```csharp
  // MirrorEngine.cs:415-436
  try { capture.TryAcquire(context); }
  catch (Exception ex) { ... }

  if (capture.Srv != null)
  {
      renderer.Render(capture, cfg);
      renderer.Present(cfg.Vsync);
      framesRendered++;
  }
  ```
  ```csharp
  // WindowCapture.cs:102-112
  public bool TryAcquire(ID3D11DeviceContext ctx, int timeoutMs = 16)
  {
      if (_sourceLost)
          throw new InvalidOperationException("Aufnahme-Fenster wurde geschlossen");

      var pool = _framePool;
      if (pool is null) return false;

      using var frame = pool.TryGetNextFrame();
      if (frame is null) return false; // noch kein neues Frame (kein Fehler)
  ```
- **Technical Explanation:**
  1. `ICaptureSource.TryAcquire` returns `bool` specifically to report whether a new frame was captured (`true`) or timed out / unavailable (`false`), yet `MirrorEngine.cs:415` discards the return value.
  2. When `capture.Srv != null` (any time after frame 1), `MirrorEngine` unconditionally calls `renderer.Render(capture, cfg)` (uploading the 64-byte cbuffer, clearing RTV, executing the full-screen pixel shader + optional cursor pass) and `renderer.Present(cfg.Vsync)` even when no new source frame exists and no config parameter changed.
  3. Worse, `WindowCapture.TryAcquire` calls non-blocking `pool.TryGetNextFrame()` and completely ignores `timeoutMs`:
     - Before the first WGC frame arrives (`capture.Srv == null`, e.g., capturing a minimized or idle window), `MirrorEngine.cs:431` skips `Render` and `Present`, turning `while (window.Running && !_stop)` into a zero-delay tight loop that saturates one CPU core at 100% and hammers `PumpMessages()` and `File.GetLastWriteTimeUtc(ConfigPath)`.
     - After frame 1, if `vsync == false`, `TryGetNextFrame()` returns in microseconds and `Present(0, None)` returns immediately, producing an unbounded CPU+GPU spin-loop rendering thousands of duplicate frames per second.
  4. In `DuplicationCapture` with `vsync == true` on an idle desktop, `TryAcquire(context, 16)` blocks 16 ms waiting for a frame, fails (`false`), and then still executes `Render` + `Present(1)` (which blocks until the next VBlank, up to another 16.6 ms), resulting in ~32 ms cycle lag on transition frames.
- **Reproduction / Measurement Method:**
  1. Set `capture_mode: "window"`, target a minimized Notepad window (or pause a window before first paint), start mirror, and observe CPU usage of `RitschyMirror.exe` (one logical core pinned near 100% via Task Manager / Windows Performance Recorder) and `mirror.log` / Process Monitor `QueryBasicInformationFile` rate on `mirror_config.json`.
  2. With `capture_mode: "window"` and `vsync: false` on a static window, measure GPU 3D engine utilization in Task Manager / RenderDoc / PresentMon (`Present()` rate spikes into thousands/sec with identical source frames).
- **Proposed Mitigation:**
  - In `WindowCapture`, subscribe to `_framePool.FrameArrived` signalling an `AutoResetEvent`, and wait up to `timeoutMs` (`_frameEvent.WaitOne(timeoutMs)`) inside `TryAcquire` when `TryGetNextFrame()` returns `null`.
  - In `MirrorEngine.RunSession`, capture `bool gotFrame = capture.TryAcquire(context, timeoutMs);` and only execute `renderer.Render` + `renderer.Present` when `gotFrame || configChanged || needsInitialPresent` (ensure one clear/present on startup so the window is never uninitialized). When idle without new frames or config changes, sleep/wait on the capture event or `MsgWaitForMultipleObjects` rather than spinning.

---

#### <a id="p0-02"></a>P0-02: `Renderer.Present` Discards `SharpGen.Runtime.Result` — Silent Device-Loss & Occlusion Failure

- **Severity:** P0 (Reliability / silent dead output on GPU reset/driver update)
- **Locations:**
  - `Renderer.cs:249`
  - `MirrorEngine.cs:434-435`
- **Relevant Code:**
  ```csharp
  // Renderer.cs:249
  public void Present(bool vsync) => _swapChain.Present(vsync ? 1u : 0u, PresentFlags.None);
  ```
  ```csharp
  // MirrorEngine.cs:433-435
  renderer.Render(capture, cfg);
  renderer.Present(cfg.Vsync);
  framesRendered++;
  ```
- **Technical Explanation:**
  - Inspected `Vortice.DXGI.dll` (`3.6.2`): `IDXGISwapChain.Present(uint, PresentFlags)` returns `SharpGen.Runtime.Result` (`HRESULT`), **not** `void` and **not** throwing on failure.
  - Because `Renderer.Present` ignores the return value, `DXGI_ERROR_DEVICE_REMOVED` (`0x887A0005`), `DXGI_ERROR_DEVICE_RESET` (`0x887A0007`), and `DXGI_STATUS_OCCLUDED` (`0x087A0001`) never throw an exception and never trigger `SessionResult.Lost` reinit.
  - Particularly in `WindowCapture` mode (where WGC runs cross-adapter and may keep delivering frames if only the *target* GPU resets or its driver restarts) or in cross-GPU `DuplicationCapture`, the render loop silently continues incrementing `framesRendered++` while presenting nothing to the dead swap chain.
- **Reproduction / Measurement Method:**
  1. Start mirroring in `window` mode (or single-GPU `monitor` mode) onto a target adapter.
  2. Trigger a TDR / GPU device reset (`dxcap -forcetdr` or disable/re-enable the target display adapter in Device Manager).
  3. Observe `MirrorEngine` logs no `Present` error (`framesRendered` keeps rising in `window` mode if the source GPU wasn't the one reset, or screen stays dead).
- **Proposed Mitigation:**
  - Return `SharpGen.Runtime.Result` from `Renderer.Present(...)` (or check inside `Present`).
  - Handle `DXGI_STATUS_OCCLUDED` (`0x087A0001`) by backing off (`Thread.Sleep` / waiting for window activation) instead of rendering at max rate; treat `Vortice.DXGI.ResultCode.DeviceRemoved` / `DeviceReset` (and log `device.DeviceRemovedReason`) by triggering `SessionResult.Lost` full reinit.

---

#### <a id="p0-03"></a>P0-03: `Renderer.TrySetExclusiveFullscreen` Ignores `SharpGen.Runtime.Result` and Always Returns `true` — Dead `fullscreen_block` Fallback

- **Severity:** P0 (Correctness / broken mouse-lock fallback in `exclusive` mode)
- **Locations:**
  - `Renderer.cs:256-260`
  - `MirrorEngine.cs:348-352`
- **Relevant Code:**
  ```csharp
  // Renderer.cs:256-260
  public bool TrySetExclusiveFullscreen(IDXGIOutput? output)
  {
      try { _swapChain.SetFullscreenState(true, output); return true; }
      catch { return false; }
  }
  ```
  ```csharp
  // MirrorEngine.cs:348-352
  if (!windowed && mode == "exclusive")
  {
      if (renderer.TrySetExclusiveFullscreen(dst.Output)) { exclusive = true; Log("Exclusive-Fullscreen aktiv."); }
      else { Log("Exclusive nicht moeglich (Cross-Adapter?) → Fallback fullscreen_block."); window.EnableCursorBlock(dst.L, dst.T, dst.R, dst.B); }
  }
  ```
- **Technical Explanation:**
  - Inspected `Vortice.DXGI.dll` (`3.6.2`): `IDXGISwapChain.SetFullscreenState(bool, IDXGIOutput)` returns `SharpGen.Runtime.Result` and **does not throw** when DXGI refuses exclusive fullscreen (e.g., `DXGI_ERROR_NOT_CURRENTLY_AVAILABLE` or `E_FAIL` on cross-adapter `dst.Output` or when another exclusive app holds the display).
  - Because `TrySetExclusiveFullscreen` discards the `Result` and unconditionally executes `return true;`, the `else` fallback at `MirrorEngine.cs:351` is unreachable for any non-throwing DXGI failure.
  - Result: On cross-adapter setups where `exclusive` fails, the log falsely reports `"Exclusive-Fullscreen aktiv."`, exclusive fullscreen is not active, and `window.EnableCursorBlock(...)` is **never called**, allowing the user's cursor to wander onto the capture display.
- **Reproduction / Measurement Method:**
  1. Set `output_mode: "exclusive"` with `source_display` and `target_display` on two different GPUs (or run while DXGI refuses exclusive state).
  2. Inspect `mirror.log`: it logs `"Exclusive-Fullscreen aktiv."` instead of `"Fallback fullscreen_block"`, and the mouse cursor can freely enter the target display.
- **Proposed Mitigation:**
  ```csharp
  public bool TrySetExclusiveFullscreen(IDXGIOutput? output)
  {
      try
      {
          var r = _swapChain.SetFullscreenState(true, output);
          return r.Success;
      }
      catch { return false; }
  }
  ```
  Also include `SwapChainFlags.AllowModeSwitch` only when `mode == "exclusive"` (if mode switching is desired) and call `ResizeBuffers` after fullscreen state transitions as required by DXGI.

---

#### <a id="p0-04"></a>P0-04: Unauthenticated Network-Bound HTTP Server (`"+"`), Missing HTTP Method Checks (`GET` Mutates State), CSRF, and Unbounded Request Body

- **Severity:** P0 (Security vulnerability: remote & cross-site unauthorized control + info disclosure + DoS)
- **Locations:**
  - `AppSettings.cs:14-16`
  - `ControlAgent.cs:38, 46-68, 98-140, 188-192`
  - `install.ps1:56-58`
- **Relevant Code:**
  ```csharp
  // AppSettings.cs:14-16
  [JsonPropertyName("agent_bind")]    public string AgentBind { get; set; } = "+";
  [JsonPropertyName("agent_port")]    public int AgentPort { get; set; } = 8788;
  [JsonPropertyName("agent_enabled")] public bool AgentEnabled { get; set; } = true;
  ```
  ```csharp
  // ControlAgent.cs:126-140
  case "/start":
      _engine.Start();
      WriteJson(ctx, 200, StatusObject());
      break;
  case "/stop":
      _engine.Stop();
      WriteJson(ctx, 200, StatusObject());
      break;
  case "/restart":
      _engine.Restart();
      WriteJson(ctx, 200, StatusObject());
      break;
  ```
  ```csharp
  // ControlAgent.cs:188-192
  private static string ReadBody(HttpListenerContext ctx)
  {
      using var r = new StreamReader(ctx.Request.InputStream, ctx.Request.ContentEncoding ?? Encoding.UTF8);
      return r.ReadToEnd();
  }
  ```
- **Technical Explanation:**
  1. **Zero authentication on LAN-wide bind:** Default `agent_bind = "+"` combined with `install.ps1:56-58` (`netsh http add urlacl url=http://+:8788/` + inbound firewall allow rule) exposes unauthenticated plaintext HTTP control to every host on the LAN. Any LAN client can:
     - Read all open window titles & process executables (`GET /windows`), monitor layout (`GET /displays`), and config (`GET /config`).
     - Reconfigure `capture_mode` to `"monitor"` (exposing private desktop instead of a game window!) or overwrite `mirror_config.json` via `POST /config`, then trigger `/restart` or `/start` (which can even lock the user's cursor out of a screen via `output_mode: "fullscreen_block"`).
  2. **CSRF / Cross-site state mutation via `GET`:** `switch (path)` (`ControlAgent.cs:126-139`) does **not** verify `method == "POST"` on `/start`, `/stop`, or `/restart`. Any untrusted website visited in the local browser can start, stop, or restart mirroring via a trivial `<img src="http://localhost:8788/start">` or `fetch(..., { mode: "no-cors" })` CSRF attack against `localhost:8788` (even when `install.ps1` wasn't run as admin and the agent fell back to `localhost`). `ControlAgent` checks neither `Origin` / `Host` / `Referer` nor a shared bearer/CSRF token.
  3. **Unbounded request body DoS:** `ReadBody` calls `r.ReadToEnd()` with no `ContentLength64` cap or byte limit; an oversized `POST /config` payload can exhaust memory or stall the single-threaded `MirrorAgent` loop (`ControlAgent.cs:77-90`).
- **Reproduction / Measurement Method:**
  1. Start app; in any browser or via `curl http://localhost:8788/start`, issue a `GET` request to `/start` or `/stop` — state mutates with HTTP 200.
  2. Issue `curl -X POST http://localhost:8788/config -d '{"capture_mode":"monitor"}'` from another origin or LAN host (with URL-ACL active) — succeeds with HTTP 200 and modifies `mirror_config.json`.
- **Proposed Mitigation:**
  - Change default `AgentBind` in `AppSettings.cs:14` to `"localhost"` so network exposure is explicit opt-in.
  - Enforce `when method == "POST"` on `/start`, `/stop`, `/restart`, and validate `Origin` / `Referer` / `Host` headers (reject cross-origin requests from arbitrary web origins unless matching the dock's own host or authenticated).
  - Add optional (and mandatory when bound to non-loopback `+`/`0.0.0.0`) Bearer/API token authentication and cap `ReadBody` at e.g. 64 KiB (`HTTP 413 Payload Too Large`).

---

#### <a id="p0-05"></a>P0-05: Non-Atomic Concurrent File I/O on `mirror_config.json` + Config-Wipe in `MergePatch` + `NaN` Corruption in `dock.html`

- **Severity:** P0 (Data loss / silent config reset during live operation)
- **Locations:**
  - `MirrorConfig.cs:123-159`
  - `MirrorEngine.cs:374-398`
  - `SettingsForm.cs:90, 130`
  - `ControlAgent.cs:117-124`
  - `web/dock.html:158`
- **Relevant Code:**
  ```csharp
  // MirrorConfig.cs:123-138, 146-159
  public static MirrorConfig Load(string path)
  {
      try { var json = File.ReadAllText(path); return JsonSerializer.Deserialize<MirrorConfig>(json, ReadOpts) ?? new MirrorConfig(); }
      catch (Exception ex) { ... return new MirrorConfig(); }
  }
  public void Save(string path) => File.WriteAllText(path, JsonSerializer.Serialize(this, WriteOpts));
  public static JsonObject MergePatch(string path, JsonObject patch)
  {
      JsonObject current;
      try { current = JsonNode.Parse(File.ReadAllText(path)) as JsonObject ?? new JsonObject(); }
      catch { current = new JsonObject(); }
      ...
      File.WriteAllText(path, current.ToJsonString(WriteOpts));
      return current;
  }
  ```
  ```javascript
  // web/dock.html:158
  $("content_offset_y").addEventListener("change", e => patch({ content_offset_y: parseInt(e.target.value || "0", 10) }));
  ```
- **Technical Explanation:**
  1. **Three threads touch `mirror_config.json` concurrently with zero synchronization or atomic writes:**
     - WinForms UI thread (`SettingsForm.TrackBar.Scroll` fires `SaveCfg()` on every slider drag tick using `File.WriteAllText`, which truncates in place).
     - `MirrorAgent` HTTP thread (`ControlAgent` `POST /config` calls `MergePatch` and `GET /status` calls `File.ReadAllText` every 2 s).
     - `MirrorRender` thread (`MirrorEngine` polls `File.GetLastWriteTimeUtc` and calls `MirrorConfig.Load`).
  2. **Silent reset to defaults:** If `MirrorEngine` reads `mirror_config.json` during the truncate-and-write window of `File.WriteAllText`, `File.ReadAllText` throws `IOException` (sharing violation) or `JsonSerializer.Deserialize` throws `JsonException` (empty/partial JSON). `MirrorConfig.Load` catches it and returns `new MirrorConfig()`, causing `MirrorEngine.cs:380-395` to apply default parameters (and update `lastCfgWrite = t`, potentially locking in the reset defaults until the next edit).
  3. **Permanent config wipe in `MergePatch`:** If `JsonNode.Parse(File.ReadAllText(path))` fails during a concurrent `SettingsForm` write or transient file lock, `MergePatch` (`MirrorConfig.cs:150`) sets `current = new JsonObject()` and **overwrites `mirror_config.json` with only the patched keys**, permanently destroying all user monitor selections (`source_key`, `target_key`, `window_exe`, etc.).
  4. **Unvalidated `MergePatch` value types + `dock.html` `NaN`:** `MergePatch` checks only key names (`LiveKeys`/`StructKeys`), not JSON value types. In `web/dock.html:158`, typing `"-"` or invalid text into `#content_offset_y` causes `parseInt("-", 10)` -> `NaN` -> `JSON.stringify` emits `{"content_offset_y": null}`. Writing `null` to an `int` property causes `MirrorConfig.Load` to throw `JsonException` on every subsequent load, resetting the entire runtime config to defaults until manually repaired.
- **Reproduction / Measurement Method:**
  1. Run mirror while continuously dragging a slider in `SettingsForm` (`TrackBar.Scroll`) and simultaneously issuing rapid `POST /config` requests to `ControlAgent`, or enter `"-"` in `dock.html`'s `Vert.-Offset` input and trigger `change`.
  2. Inspect `mirror_config.json` (`"content_offset_y": null` or missing keys) and `mirror.log` / stderr (`[config] Lesefehler`).
- **Proposed Mitigation:**
  - Protect all config reads/writes with an in-process lock (and `FileShare.ReadWrite` or retry with brief backoff on `IOException`).
  - Write via temp file (`path + ".tmp"`) + `File.Move(tmp, path, overwrite: true)` (or `File.Replace`) for atomic updates.
  - Validate value types and numeric ranges inside `MergePatch` (reject `null` / wrong JSON kinds with HTTP `400`), and guard `Number.isFinite(...)` in `web/dock.html`.
  - In `MirrorEngine` hot-reload, return `MirrorConfig?` (null on transient read failure) so the loop keeps the previous valid config and does **not** advance `lastCfgWrite` on error.

---

#### <a id="p0-06"></a>P0-06: Silent Startup, `Preflight()` Blind Spots, and Unsurfaced `LastError` Across Tray / Settings / Dock

- **Severity:** P0 (Primary cause of "app appears to do nothing")
- **Locations:**
  - `Program.cs:20-25, 29-35`
  - `TrayContext.cs:68-75, 88-93, 102-103, 140-148, 170-181`
  - `MirrorEngine.cs:130-141, 165-191`
  - `SettingsForm.cs:65-87`
  - `ControlAgent.cs:126-129`
  - `web/dock.html:247-272`
- **Relevant Code:**
  ```csharp
  // MirrorEngine.cs:130-141
  public string? Preflight()
  {
      var displays = EnumerateDisplays();
      if (displays.Count == 0) return "Keine Displays gefunden";
      var cfg = MirrorConfig.Load(ConfigPath);
      var ids = displays.Select(d => (Key: d.Key, Label: d.Friendly)).ToList();
      var (_, se) = ResolveSelection(cfg.SourceKey, cfg.SourceLabel, cfg.SourceDisplay, ids, "Quell");
      if (se.Length != 0) return se;
      var (_, de) = ResolveSelection(cfg.TargetKey, cfg.TargetLabel, cfg.TargetDisplay, ids, "Ziel");
      if (de.Length != 0) return de;
      return null;
  }
  ```
  ```csharp
  // TrayContext.cs:88-93, 170-181
  if (_app.AutostartMirror)
  {
      var err = _engine.Preflight();
      if (err == null) _engine.Start();
      else _engine.Log("Autostart-Mirror übersprungen: " + err);
  }
  ...
  private void RefreshUi()
  {
      bool running = _engine.IsRunning;
      ...
      _tray.Text = $"RitschyMirror — {(running ? "läuft" : "idle")}\n{bind}";
  }
  ```
- **Technical Explanation:**
  - `Preflight()` never checks `cfg.ResolveCaptureMode() == "window"`: it validates `SourceKey` even when unused and fails to validate `WindowEnum.Resolve(cfg.WindowExe, cfg.WindowTitle)`. As a result, `window` mode with an empty/closed window passes `Preflight()` and immediately dies asynchronously on `MirrorRender` (`SessionResult.Fatal`).
  - `TrayContext.RefreshUi()`, `SettingsForm`, and `web/dock.html` never display `_engine.LastError` (even though `ControlAgent.StatusObject()` already serializes `"error"` at `ControlAgent.cs:178`!).
  - `ControlAgent` `/start` (`ControlAgent.cs:126-129`) does not run `Preflight()` at all.
  - `Program.Main()` has no unhandled-exception handlers and silently swallows `EventWaitHandle.OpenExisting(ShowSettingsEvent).Set()` failures (`Program.cs:23`).
- **Reproduction / Measurement Method:**
  1. Launch `RitschyMirror.exe` normally with default settings: no window appears (`AutostartMirror = false`, tray icon enters Windows overflow).
  2. Set `capture_mode: "window"` with `window_exe: ""` and click Start in Settings or Tray: `Preflight()` returns `null`, `MirrorRender` exits in milliseconds with `LastError = "Kein Fenster ausgewählt"`, and neither Tray nor Settings nor `dock.html` notifies the user.
- **Proposed Mitigation:** See **Section 4 (Diagnostic Improvements & Patch Design)** for exact minimal non-destructive patches.

---

#### <a id="p0-07"></a>P0-07: Default `source_display == target_display == 0` With No Self-Mirror / Mouse-Lockout Guard

- **Severity:** P0 (Usability / desktop lockout hazard)
- **Locations:**
  - `mirror_config.json:19-21`
  - `installer/default_config/mirror_config.json:24-26`
  - `MirrorEngine.cs:262-357`
  - `Win32Window.cs:68-74`
- **Relevant Code:**
  ```json
  // installer/default_config/mirror_config.json:24-26
  "source_display": 0,
  "target_display": 0,
  "output_mode": "windowed",
  ```
  ```csharp
  // MirrorEngine.cs:310-322, 334, 353-356
  var (srcIdx, srcErr) = ResolveSelection(...);
  ...
  x = dst.L; y = dst.T; outW = dst.R - dst.L; outH = dst.B - dst.T; borderless = true;
  ...
  else if (!windowed && mode == "fullscreen_block")
      window.EnableCursorBlock(dst.L, dst.T, dst.R, dst.B);
  ```
- **Technical Explanation:**
  - Both default config files specify `source_display: 0` and `target_display: 0` with empty `source_key`/`target_key`.
  - Neither `Preflight()`, `RunSession()`, nor `SettingsForm` checks whether `srcIdx == dstIdx` in `monitor` mode.
  - If a user switches `output_mode` to `borderless`, `fullscreen_block`, or `exclusive` before choosing a separate capture display (or tests on a 1-monitor PC), the app creates a `WS_EX_TOPMOST` window (`Win32Window.cs:69`) over Display 0 while capturing Display 0 — creating a recursive hall-of-mirrors overlay covering their desktop, and in `fullscreen_block` mode trapping/excluding the mouse cursor from their only monitor!
- **Reproduction / Measurement Method:**
  1. On a 1-monitor machine (or with `source_display == target_display == 0`), select `output_mode: "fullscreen_block"` and start mirroring.
  2. Display 0 is covered by a topmost recursive mirror window and the mouse cursor is locked out of Display 0 until `ESC` / `Alt+F4` / Task Manager.
- **Proposed Mitigation:**
  - In `Preflight()` and `RunSession()`, reject `captureMode == "monitor" && srcIdx == dstIdx && mode != "windowed"` (or require explicit confirmation / show clear diagnostic `"Quell- und Ziel-Monitor sind identisch — Vollbild würde den eigenen Desktop verdecken"`). Allow `windowed` mode for single-monitor preview tests, or disable `fullscreen_block` cursor lock when `srcIdx == dstIdx`.

---

#### <a id="p0-08"></a>P0-08: Unprotected `RunSession()` Setup Leaks DXGI/D3D11 COM Objects & `Win32Window` on Exception, and Retries Permanent Errors for 19.75 s

- **Severity:** P0 (COM resource leak / ghost HWND / delayed error reporting)
- **Locations:**
  - `MirrorEngine.cs:154-193, 223-345, 442-453`
  - `WindowCapture.cs:60-63`
- **Relevant Code:**
  ```csharp
  // MirrorEngine.cs:161-175
  try { (result, frames) = RunSession(); }
  catch (Exception ex)
  {
      LastError = ex.Message;
      Log("FEHLER (Render-Session): " + ex);
      result = SessionResult.Lost;
  }
  ```
  ```csharp
  // MirrorEngine.cs:294-340
  D3D11CreateDevice(dst.Adapter, ..., out device, out context).CheckError();
  ...
  capture = new WindowCapture(device, hwnd, winHdr, cfg.ShowCursor);
  ...
  var window = new Win32Window("RitschyMirror", x, y, outW, outH, borderless);
  var renderer = new Renderer(factory, device, context, window.Hwnd, outW, outH, cfg.OutputBitDepth);
  ```
- **Technical Explanation:**
  1. `RunSession()` creates `factory`, `adapters`, `displays` (`IDXGIOutput6`), `device`, `context`, `capture`, `window`, and `renderer` without a `try { ... } finally { ... }` cleanup block. Cleanup only runs at lines `442-452` if the loop is reached and exited cleanly.
  2. If **any** step in `RunSession()` throws (e.g., `DuplicateOutput1` throws `E_ACCESSDENIED` or `DXGI_ERROR_UNSUPPORTED`, `WindowCapture` throws `UnauthorizedAccessException` on an elevated window, `Renderer` throws on HLSL compile or `CreateSwapChainForHwnd`), every previously created COM object (`IDXGIFactory2`, `IDXGIAdapter1[]`, `IDXGIOutput6[]`, `ID3D11Device`, `ID3D11DeviceContext`, `ICaptureSource`) and any created `Win32Window` (`HWND` already shown via `ShowWindow` at `Win32Window.cs:77`!) is **leaked**.
  3. Worse, `RenderThreadMain()` classifies every caught exception as `SessionResult.Lost`, repeating the leaking setup **9 times** (1 initial + 8 retries with exponential backoff `250+500+1000+2000+4000+4000+4000+4000 = 19.75 s`; note `MirrorEngine.cs:188` caps `1 << Math.Min(consecutive - 1, 4)` at `4000 ms` despite the `"max 5 s"` comment on line 187) even for permanent errors (`DXGI_ERROR_UNSUPPORTED`, `E_ACCESSDENIED`, `UnauthorizedAccessException`), overwriting `LastError` at line 182 with a generic retry-exhausted message instead of the root cause!
  4. Similarly, in `WindowCapture` constructor (`WindowCapture.cs:60-63`), if `CreateItemForWindow` or `StartSession` throws, `_d3dDevice` from line 60 is never disposed.
- **Reproduction / Measurement Method:**
  1. Select an elevated Administrator window (e.g., an elevated CMD or admin game) in `window` mode from unelevated `RitschyMirror.exe` and start mirroring; or force `DuplicateOutput1` failure (e.g. RDP session).
  2. Observe `mirror.log`: `RunSession()` logs 9 full device/enumeration cycles over ~19.75 s before stopping, leaking `ID3D11Device`/DXGI handles on every iteration.
- **Proposed Mitigation:**
  - Wrap `RunSession()` resources in `try/finally` (or local `using`/null-safe cleanup helper) so `renderer`, `window`, `capture`, `context`, `device`, `displays`, `adapters`, and `factory` are deterministically disposed on any early throw.
  - Wrap `WindowCapture` constructor setup in `try/catch` to dispose `_d3dDevice` / `StopSession()` on failure.
  - Classify permanent HRESULTs (`E_ACCESSDENIED`, `DXGI_ERROR_UNSUPPORTED`, `UnauthorizedAccessException`, shader compile failures) as `SessionResult.Fatal` (no 19.75 s retry loop) while preserving the specific root-cause message in `LastError`.

---

### P1 Findings

#### <a id="p1-01"></a>P1-01: Swap Chain Lacks `FrameLatencyWaitableObject` (`MaxFrameLatency = 1`) and `AllowTearing` Support

- **Severity:** P1 (Frame pacing / capture-to-present latency & broken `vsync=false`)
- **Locations:**
  - `Renderer.cs:48-64, 249`
- **Relevant Code:**
  ```csharp
  // Renderer.cs:48-63, 249
  var scDesc = new SwapChainDescription1
  {
      ...
      BufferCount = 2,
      Scaling = Scaling.Stretch,
      SwapEffect = SwapEffect.FlipDiscard,
      AlphaMode = AlphaMode.Ignore,
      Flags = SwapChainFlags.None,
  };
  _swapChain = factory.CreateSwapChainForHwnd(_device, hwnd, scDesc);
  ...
  public void Present(bool vsync) => _swapChain.Present(vsync ? 1u : 0u, PresentFlags.None);
  ```
- **Technical Explanation:**
  1. `SwapChainFlags.FrameLatencyWaitableObject` is omitted, and `IDXGIDevice1.MaximumFrameLatency` is left at the D3D11 default (3). Without waiting on `IDXGISwapChain2.GetFrameLatencyWaitableObject()` (with `MaximumFrameLatency = 1`) **before** `TryAcquire` + `Render`, `Present(1)` stalls asynchronously inside the DXGI queue, adding 1–2 frames of input-to-capture-card latency and creating phase mismatch with `TryAcquire(16)`.
  2. `SwapChainFlags.AllowTearing` is omitted, and `Present(0, PresentFlags.None)` never passes `PresentFlags.AllowTearing`. Under Flip-model (`FlipDiscard`) in windowed/borderless mode, `Present(0, PresentFlags.None)` still waits for DWM composition unless `AllowTearing` is enabled on the swap chain (when supported via `IDXGIFactory5.PresentAllowTearing`). Thus toggling `vsync = false` in `SettingsForm` / `dock.html` wastes GPU work without achieving true low-latency scanout.
- **Reproduction / Measurement Method:**
  - Inspect swap chain properties via PresentMon / GPUView / PIX while toggling `vsync` in `borderless` mode: `AllowTearing` flag is absent, and flip queue depth exceeds 1 under load.
- **Proposed Mitigation:**
  - Query `factory.QueryInterfaceOrNull<IDXGIFactory5>()?.PresentAllowTearing == true`; set `SwapChainFlags.FrameLatencyWaitableObject` (plus `SwapChainFlags.AllowTearing` when supported and not exclusive). Wait on the waitable handle (`WaitForSingleObjectEx`) before frame acquisition/render when paced to target refresh, or pass `PresentFlags.AllowTearing` with `SyncInterval = 0` when `vsync == false` and not exclusive fullscreen.

---

#### <a id="p1-02"></a>P1-02: Cross-Adapter Desktop Duplication Incurs Extra Cross-GPU DWM Transfer Overhead

- **Severity:** P1 (Significant GPU/PCIe overhead in multi-GPU setups)
- **Locations:**
  - `MirrorEngine.cs:319-323`
  - `Capture.cs:85`
  - `docs/ARCHITECTURE.md:10-12`
- **Relevant Code:**
  ```csharp
  // MirrorEngine.cs:319-322
  D3D11CreateDevice(src.Adapter, DriverType.Unknown, DeviceCreationFlags.BgraSupport, featureLevels,
      out device, out context).CheckError();
  Log($"Quelle = Display {srcIdx} ({src.Name}), Ziel = Display {dstIdx} ({dst.Name}), output_mode={mode}, layout={cfg.LayoutMode}");
  capture = new DuplicationCapture(device, src.Output);
  ```
- **Technical Explanation:**
  - In `monitor` capture mode, the D3D11 device and DXGI swap chain are always created on `src.Adapter` because `DuplicateOutput1` requires a device on the output's adapter.
  - When `src.Adapter != dst.Adapter` (multi-GPU / iGPU + dGPU setups), every `Present()` must be copied by DWM across adapters over system memory / PCIe (`src.Adapter` -> shared staging -> `dst.Adapter`), **after** `DuplicationCapture` already executed a full-frame `CopyResource` (`Capture.cs:85`), and exclusive fullscreen is impossible.
  - Note: For same-adapter setups this is optimal; for cross-adapter setups, sharing via `D3D11` cross-adapter shared textures (`SharedNthandle` / `SharedResource`) or explicitly documenting/profiling cross-adapter vs WGC cost is necessary if target rendering should stay on `dst.Adapter`.
- **Reproduction / Measurement Method:**
  - Mirror an output on GPU A to an output on GPU B in `monitor` mode and inspect DWM `Copy` engine usage and latency via GPUView / Task Manager.
- **Proposed Mitigation:**
  - Measure cross-adapter DWM copy cost vs explicit `ID3D11Device` on `dst.Adapter` using `ResourceOptionFlags.Shared` / `SharedNthandle` (only if `dst.Adapter` supports cross-adapter heaps) or prefer `WindowCapture` on hybrid rigs; expose cross-adapter status in telemetry/diagnostics so users know why `exclusive` fell back and DWM copy overhead is occurring.

---

#### <a id="p1-03"></a>P1-03: `DuplicationCapture.TryAcquire` Copies Full FP16 Desktop on Cursor-Only Events & `GetFramePointerShape` Ignores `Result`

- **Severity:** P1 (Wasted GPU memory bandwidth + potential corrupted cursor bitmap)
- **Locations:**
  - `Capture.cs:76-92, 122-140`
- **Relevant Code:**
  ```csharp
  // Capture.cs:76-92
  Result r = dup.AcquireNextFrame((uint)timeoutMs, out OutduplFrameInfo frameInfo, out IDXGIResource? resource);
  if (r == Vortice.DXGI.ResultCode.WaitTimeout)
      return false;
  r.CheckError();

  try
  {
      using var tex = resource!.QueryInterface<ID3D11Texture2D>();
      EnsureTarget(tex.Description);
      ctx.CopyResource(_copyTex!, tex);
      UpdateCursor(frameInfo);
  }
  finally
  {
      resource?.Dispose();
      dup.ReleaseFrame();
  }
  return true;
  ```
  ```csharp
  // Capture.cs:136-137
  dup.GetFramePointerShape((uint)size, handle.AddrOfPinnedObject(), out uint _, out OutduplPointerShapeInfo info);
  BuildCursorTexture(_shapeBuf, info);
  ```
- **Technical Explanation:**
  1. DXGI Desktop Duplication wakes `AcquireNextFrame` whenever the mouse cursor moves or changes shape even if **zero desktop pixels changed** (`frameInfo.LastPresentTime == 0` and `frameInfo.AccumulatedFrames == 0`). `DuplicationCapture.TryAcquire` does not check `frameInfo.LastPresentTime != 0 || frameInfo.AccumulatedFrames > 0` before calling `ctx.CopyResource(_copyTex!, tex)` (`Capture.cs:85`), unconditionally copying the entire FP16 framebuffer (e.g., ~59 MB for 5120x1440 or ~66 MB for 3840x2160) on every cursor movement over a static screen (when `_copyTex` already exists).
  2. `GetFramePointerShape` returns `SharpGen.Runtime.Result` (`Vortice.DXGI.dll` 3.6.2), which is **not checked** (`Capture.cs:136`). On failure (e.g., `DXGI_ERROR_MORE_DATA`), `info` can be uninitialized/zeroed or `_shapeBuf` stale while `BuildCursorTexture` runs inside `try/catch`.
- **Reproduction / Measurement Method:**
  - Leave desktop static at 4K/ultrawide and wiggle mouse continuously; profile GPU Copy/3D queue with GPUView or RenderDoc — `CopyResource` executes on every cursor tick despite `AccumulatedFrames == 0`.
- **Proposed Mitigation:**
  - Skip `CopyResource` when `_copyTex != null && frameInfo.LastPresentTime == 0 && frameInfo.AccumulatedFrames == 0` (still call `UpdateCursor` and return `true` only if `ShowCursor` is enabled or a frame image changed).
  - Check `var pr = dup.GetFramePointerShape(...); if (pr.Success) BuildCursorTexture(_shapeBuf, info);`.

---

#### <a id="p1-04"></a>P1-04: `WindowCapture.TryAcquire` Pops Only 1 Frame Per Cycle & Corrupts `_poolW/_poolH` If `pool.Recreate` Fails

- **Severity:** P1 (Added frame latency / stalled resize recovery in WGC mode)
- **Locations:**
  - `WindowCapture.cs:110-128`
- **Relevant Code:**
  ```csharp
  // WindowCapture.cs:110-128
  using var frame = pool.TryGetNextFrame();
  if (frame is null) return false;
  ...
  var content = frame.ContentSize;
  if (content.Width > 0 && content.Height > 0 && (content.Width != _poolW || content.Height != _poolH))
  {
      _poolW = content.Width; _poolH = content.Height;
      try { pool.Recreate(_d3dDevice, DirectXPixelFormat.R16G16B16A16Float, 2, content); } catch { /* nächster Versuch */ }
  }
  ```
- **Technical Explanation:**
  1. `Direct3D11CaptureFramePool.CreateFreeThreaded(..., numberOfBuffers: 2, ...)` allocates 2 queued frame slots. `TryAcquire` calls `TryGetNextFrame()` only **once** per `Present()` cycle. When the captured window renders at 120–240 FPS while the output swap chain presents at 60 Hz VSync, the 2-buffer pool remains full/1-frame stale instead of draining queued frames down to the newest one.
  2. Lines `126-127` overwrite `_poolW = content.Width; _poolH = content.Height;` **before** `pool.Recreate(...)` runs! If `Recreate` throws (caught by the silent `catch`), the comment claims `"/* nächster Versuch */"` ("next attempt"), **but on subsequent frames `content.Width == _poolW && content.Height == _poolH`, so `Recreate` is NEVER retried** until the window is resized a second time!
- **Reproduction / Measurement Method:**
  - Run a 240 FPS game in `window` mode mirrored to a 60 Hz display (`vsync = true`): frame queue holds stale frame(s) until drained. If `pool.Recreate` throws during a transient resize/device hiccup, pool dimensions remain permanently mismatched to `content`.
- **Proposed Mitigation:**
  - Drain queued frames (`while (pool.TryGetNextFrame() is { } next) { frame.Dispose(); frame = next; }`) so only the freshest frame is copied to `_copyTex`.
  - Update `_poolW` and `_poolH` **only after** `pool.Recreate(...)` succeeds.

---

#### <a id="p1-05"></a>P1-05: Color Pipeline & Tone-Mapping Defects (`TmBt2390` Curve, Wide-Gamut Clipping, Gamma Black-Floor Lift, WGC HDR Stale/Minimized Failure)

- **Severity:** P1 (Incorrect HDR brightness/color accuracy & stale WGC HDR state)
- **Locations:**
  - `Shaders.cs:54, 73-84, 98-102, 109-126`
  - `MirrorEngine.cs:240-241, 296-303, 517-518`
  - `WindowCapture.cs:151-154`
  - `Capture.cs:58-60`
- **Relevant Code:**
  ```hlsl
  // Shaders.cs:78-84, 98-126
  float3 TmBt2390(float3 x, float wp)
  {
      float L = max(Luminance(x), 1e-5);
      float Lt = (L * (1.0 + L / (wp * wp))) / (1.0 + L); // weicher Knie-Verlauf
      return x * (Lt / L);
  }
  ...
  if (SrcIsLinear)
      col = max(col, 0);
  else
      col = SrgbToLinear(saturate(col));
  col *= SrcScale;
  ...
  col = pow(max(col, 1e-6), 1.0 / max(Gamma, 1e-3));
  ```
  ```csharp
  // MirrorEngine.cs:297-303
  bool winHdr = false;
  if (GetWindowRect(hwnd, out RECT wr))
  {
      int cx = (wr.Left + wr.Right) / 2, cy = (wr.Top + wr.Bottom) / 2;
      foreach (var d in displays)
          if (cx >= d.L && cx < d.R && cy >= d.T && cy < d.B) { winHdr = d.Hdr; break; }
  }
  ```
- **Technical Explanation:**
  1. **`TmBt2390` is not ITU-R BT.2390 EETF:** `Lt = (L * (1.0 + L / (wp * wp))) / (1.0 + L)` is Extended Reinhard applied to scalar luminance `L`, **not** BT.2390's PQ-domain Hermite spline EETF. At `L = 1.0` (target paperwhite, e.g., 200 nits SDR UI/midtones inside an HDR desktop) and `wp = 5.0` (`1000 / 200`), `Lt = 1.04 / 2.0 = 0.52`, darkening reference white and midtones by ~48% linear (~75% sRGB) instead of keeping luminance `1:1` below a PQ knee point (`KS`).
  2. **`TmAces` (`Shaders.cs:73-77`) ignores `SrcPeak` (`wp`):** Changing `source_peak_nits` has no effect under `operator = "aces"` (except disabling tonemapping completely when `source_peak_nits <= target_paperwhite`).
  3. **Wide-gamut negative scRGB coordinate clipping:** `R16G16B16A16_Float` scRGB represents colors outside the Rec.709/sRGB gamut (DCI-P3 / BT.2020) using negative RGB components. `col = max(col, 0)` at `Shaders.cs:99` hard-clips negative channels before `Luminance()`, tone mapping, and `Saturation`, causing hue distortion on saturated HDR highlights/primaries.
  4. **Gamma black-floor lift (`Shaders.cs:125`):** `pow(max(col, 1e-6), 1.0 / max(Gamma, 1e-3))` replaces pure black `0.0` with `1e-6` prior to `pow`. When `Gamma = 2.5` or `3.0`, `pow(1e-6, 1/3.0) = 0.01`, which `LinearToSrgb(0.01)` encodes to `~0.10` (`~25/255`), turning true black bars and shadows visibly grey.
  5. **`WindowCapture` HDR detection fails on minimized/moved windows:** `MirrorEngine.cs:298-302` checks the midpoint `(cx, cy)` of `GetWindowRect` only once at session start (`WindowCapture.RefreshSourceState` at `WindowCapture.cs:154` is a no-op). If the window is minimized at startup (`GetWindowRect` returns `(-32000, -32000)`), `winHdr` stays `false` permanently; moving a window between HDR and SDR monitors or toggling Windows HDR mid-session leaves the wrong color path active.
  6. **SDR ACM risk & absent HDR output mode:** `Capture.cs:58-60` and `MirrorEngine.cs:240-241` treat `RgbFullG10NoneP709` unconditionally as HDR without inspecting `MaxLuminance` / `MaxFullFrameLuminance` (Windows 11 Auto Color Management on an SDR monitor can compose in `G10NoneP709` with SDR luminance). Meanwhile `Renderer.cs:127` hardcodes `OutputIsHdr = 0` and never calls `IDXGISwapChain3.SetColorSpace1`.
- **Reproduction / Measurement Method:**
  1. Render a synthetic 200-nit (`2.5, 2.5, 2.5` scRGB) white patch on an HDR monitor with `source_peak_nits=1000, target_paperwhite=200, operator=bt2390`: `PSMain` outputs linear `0.52` (`LinearToSrgb(0.52) = 0.7484`, i.e., `~191/255` sRGB) instead of `~1.0` / knee-preserved white.
  2. Paint pure `0.0` black on an SDR source and set `gamma = 3.0`: output pixel reads `~25/255` instead of `0/255`.
  3. Minimize an HDR window, start mirror in `window` mode, then restore it: `mirror.log` records `HDR=False`.
- **Proposed Mitigation:**
  - Implement true ITU-R BT.2390 PQ-space Hermite spline EETF (preserving `1:1` below knee `KS`) for `bt2390`.
  - Use a safe `0.0` guard (`col > 0.0 ? pow(col, invGamma) : 0.0`) instead of `max(col, 1e-6)` in `PSMain`.
  - Clamp/desaturate negative wide-gamut scRGB coordinates along luminance (`col = max(col, 0)` only after gamut compression toward neutral `Luminance(col)` or matrix-aware gamut mapping).
  - For `WindowCapture`, re-query `MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)` + `IDXGIOutput6` (or CCD `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO`) in `RefreshSourceState()` instead of startup-only `GetWindowRect` midpoint.

---

#### <a id="p1-06"></a>P1-06: `MirrorEngine.Stop()` Race Condition on 4 s Timeout & Blocking UI / HTTP Threads

- **Severity:** P1 (Thread race / UI & HTTP dock freeze)
- **Locations:**
  - `MirrorEngine.cs:76-85`
  - `ControlAgent.cs:77-90, 131-139`
  - `TrayContext.cs:132-150`
  - `SettingsForm.cs:66-68`
- **Relevant Code:**
  ```csharp
  // MirrorEngine.cs:76-85
  public void Stop()
  {
      Thread? t;
      lock (_gate) { _stop = true; t = _thread; }
      if (t != null && t.IsAlive && Thread.CurrentThread != t)
          t.Join(4000);
      lock (_gate) { _thread = null; }
  }
  public void Restart() { Stop(); Start(); }
  ```
- **Technical Explanation:**
  1. If the render thread takes > 4000 ms to unwind (e.g., blocked inside a slow `SetFullscreenState` / `TryRecoverCapture` / DXGI teardown), `t.Join(4000)` returns `false`, yet `Stop()` sets `_thread = null` anyway (`MirrorEngine.cs:82`).
  2. Calling `Start()` (e.g., inside `Restart()`) immediately sees `IsRunning == false`, resets `_stop = false`, and spawns a **second concurrent `MirrorRender` thread** while the first is still tearing down or running! Both threads then compete on the same DXGI output, `Win32Window`, and `mirror.log`.
  3. Because `Stop()` calls `t.Join(4000)` synchronously, clicking `"Mirror stoppen"` or `"Neustart"` freezes the WinForms UI thread (`TrayContext` / `SettingsForm`) and freezes the single-threaded `ControlAgent` HTTP loop (`POST /stop`, `POST /restart`) for up to 4 seconds (causing `web/dock.html`'s 2-second `poll()` to time out / flash `"Agent nicht erreichbar"`).
- **Reproduction / Measurement Method:**
  - Issue `POST /restart` from `web/dock.html` while `TryRecoverCapture` or `ExitFullscreen` takes > 2 s; `poll()` fails and `ControlAgent` stops accepting HTTP requests until `Join` completes.
- **Proposed Mitigation:**
  - Never null `_thread` while `t.IsAlive` is still `true` (clear `_thread` in a `finally` on exit or keep tracking the live thread and reject/serialize overlapping `Start()` until the old thread terminates; optionally track `CancellationTokenSource` / `Win32Window.PostClose` to wake `PumpMessages` immediately).
  - Dispatch `ControlAgent` request handling asynchronously or perform `Stop`/`Restart` via a serialized engine command queue / `Task` so neither the WinForms UI thread nor HTTP listener blocks for 4 s.

---

#### <a id="p1-07"></a>P1-07: `Win32Window` Misses `WM_SIZE` Swap Chain Resizing, `CreateWindowEx` Null Check, and Double-Destroys Closed HWNDs

- **Severity:** P1 (Broken windowed resize + invalid HWND hazard)
- **Locations:**
  - `Win32Window.cs:68-78, 98-112, 203-216`
  - `Renderer.cs:39-64`
- **Relevant Code:**
  ```csharp
  // Win32Window.cs:68-78
  uint style = borderless ? 0x80000000 /*WS_POPUP*/ : 0x00CF0000 /*WS_OVERLAPPEDWINDOW*/;
  ...
  Hwnd = CreateWindowEx(...);
  if (Hwnd != IntPtr.Zero) { lock (s_lock) s_windows[Hwnd] = this; }
  ShowWindow(Hwnd, 5 /*SW_SHOW*/);
  ```
  ```csharp
  // Win32Window.cs:207-212 & 98-107
  case 0x0002: // WM_DESTROY
      Running = false;
      lock (s_lock) s_windows.Remove(hWnd);
      DisableCursorBlock();
      PostQuitMessage(0);
      return IntPtr.Zero;
  ...
  public void Destroy()
  {
      DisableCursorBlock();
      var h = Hwnd; Hwnd = IntPtr.Zero;
      if (h != IntPtr.Zero) { lock (s_lock) s_windows.Remove(h); DestroyWindow(h); }
  ```
- **Technical Explanation:**
  1. `windowed` mode uses `WS_OVERLAPPEDWINDOW` (`Win32Window.cs:68`), allowing the user to resize or maximize the window. Neither `Win32Window` nor `Renderer` handles `WM_SIZE` (`0x0005`): `Renderer.Width`/`Height` stay frozen at initial dimensions and `_swapChain.ResizeBuffers(...)` is never called, causing DWM to stretch a stale-resolution backbuffer.
  2. If `CreateWindowEx` returns `IntPtr.Zero`, no exception is thrown (`Win32Window.cs:71-78`); it calls `ShowWindow(IntPtr.Zero, 5)` and crashes downstream in `CreateSwapChainForHwnd`.
  3. When the user closes the mirror window via `ESC` (`line 214`) or `WM_CLOSE` (`line 205`), `InstanceWndProc` calls `DestroyWindow(hWnd)` -> `WM_DESTROY` runs, yet `Hwnd` is not cleared to `IntPtr.Zero`. `MirrorEngine.cs:447` then calls `window.Destroy()`, calling `DestroyWindow(h)` a second time on an already destroyed handle.
- **Reproduction / Measurement Method:**
  - Launch in `windowed` mode (`1280x720`) and maximize or drag-resize the window to 2560x1440: swap chain stays 1280x720 and upscales blurrily.
- **Proposed Mitigation:**
  - Check `if (Hwnd == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error(), "CreateWindowEx failed");`.
  - Set `Hwnd = IntPtr.Zero` inside `WM_DESTROY` (`Win32Window.cs:207-212`).
  - Handle `WM_SIZE` (filtering `SIZE_MINIMIZED`) and invoke `renderer.Resize(newW, newH)` (releasing `_rtv`, calling `_swapChain.ResizeBuffers(0, w, h, Format.Unknown, flags)`, recreating `_rtv`, and updating `Width`/`Height`).

---

#### <a id="p1-08"></a>P1-08: `WH_MOUSE_LL` Outer-Edge Clamping Traps Cursor Inside `_blockRect` + Missing Queue Sync & High Per-Event Marshaling Overhead

- **Severity:** P1 (Cursor trapping on outer monitor edge / potential hook teardown stall)
- **Locations:**
  - `Win32Window.cs:124-186`
- **Relevant Code:**
  ```csharp
  // Win32Window.cs:131-145, 166-183
  _hookThread = new Thread(() =>
  {
      _hookThreadId = GetCurrentThreadId();
      _mouseHook = SetWindowsHookEx(14 /*WH_MOUSE_LL*/, _mouseProc!, GetModuleHandle(null), 0);
      ready.Set();
      while (GetMessage(out var msg, IntPtr.Zero, 0, 0) > 0) ...
  }) { IsBackground = true, Name = "MirrorMouseHook" };
  ...
  var data = Marshal.PtrToStructure<MSLLHOOKSTRUCT>(lParam);
  ...
  if (min == dl)      nx = _blockRect.Left - 1;
  else if (min == dr) nx = _blockRect.Right;
  else if (min == dt) ny = _blockRect.Top - 1;
  else                ny = _blockRect.Bottom;
  _inReposition = true;
  SetCursorPos(nx, ny);
  _inReposition = false;
  return new IntPtr(1);
  ```
- **Technical Explanation:**
  1. **Outer-edge `SetCursorPos` clamping trap:** Suppose the target monitor is on the outer right edge of the Windows virtual desktop (`[1920, 0, 3840, 1080]`), and the cursor enters near the right half (`x > 2880`, e.g. via fast movement, Alt+Tab, or monitor re-layout). `min == dr` computes `nx = _blockRect.Right = 3840`, which is **outside** the Windows virtual desktop (`0..3839`). Windows silently clamps `SetCursorPos(3840, y)` back to `3839` — which is **still inside `_blockRect`**! The same occurs on any outer top (`Top - 1 < minTop`), bottom (`Bottom > maxBottom`), or left (`Left - 1 < minLeft`) virtual-desktop edge when no adjacent monitor exists on that side.
  2. **Message queue creation race on teardown:** `ready.Set()` runs before `GetMessage` guarantees the thread's message queue exists; if `DisableCursorBlock()` immediately calls `PostThreadMessage(_hookThreadId, WM_QUIT, ...)`, `PostThreadMessage` can fail silently (`ERROR_INVALID_THREAD_ID`), causing `t.Join(2000)` to stall for 2 full seconds.
  3. **Silent hook failure & per-event marshaling:** `_mouseHook == IntPtr.Zero` (e.g., if an antivirus/security policy blocks `WH_MOUSE_LL`) is never checked or logged. `Marshal.PtrToStructure<MSLLHOOKSTRUCT>(lParam)` incurs managed marshaling overhead on every system-wide `WM_MOUSEMOVE` (up to 4–8 kHz on gaming mice) instead of `unsafe { *(MSLLHOOKSTRUCT*)lParam }` (unsafe is already enabled in `MirrorTool.csproj:15`), and `MirrorMouseHook` runs at default `Normal` priority despite Windows' strict `LowLevelHooksTimeout`.
- **Reproduction / Measurement Method:**
  - Configure target display as rightmost monitor; warp cursor onto right half (or temporarily move window/alt-tab); moving mouse further right pins cursor at `x = Right - 1` inside the blocked display instead of pushing back onto the valid primary monitor.
- **Proposed Mitigation:**
  - Track the last known valid cursor position outside `_blockRect` (or clamp `(nx, ny)` against `MonitorFromPoint(..., MONITOR_DEFAULTTONEAREST)` / fallback to the source monitor's center/nearest valid edge outside `_blockRect`).
  - Call `PeekMessage(out _, IntPtr.Zero, 0, 0, 0)` on `MirrorMouseHook` before `ready.Set()` so the queue exists prior to `PostThreadMessage`.
  - Check `_mouseHook == IntPtr.Zero` and log `Marshal.GetLastWin32Error()`; elevate hook thread to `ThreadPriority.AboveNormal`; read `MSLLHOOKSTRUCT` via `unsafe` pointer dereference.

---

#### <a id="p1-09"></a>P1-09: `SettingsForm` `async void CheckForUpdates` Crash on Closed Form + Unvalidated URL Execution

- **Severity:** P1 (Unhandled UI crash / security hygiene)
- **Locations:**
  - `SettingsForm.cs:280-309`
  - `TrayContext.cs:110-130`
  - `UpdateCheck.cs:30-44`
- **Relevant Code:**
  ```csharp
  // SettingsForm.cs:280-296
  private async void CheckForUpdates(Button btn)
  {
      var old = btn.Text;
      btn.Enabled = false; btn.Text = "prüfe…";
      var r = await UpdateCheck.CheckAsync();
      btn.Enabled = true; btn.Text = old;
      if (r is null) { MessageBox.Show(this, ...); }
      ...
      OpenUrl(r.Url);
  }
  ```
- **Technical Explanation:**
  1. `CheckForUpdates` is `async void` on the WinForms SynchronizationContext. If the user clicks `"↻ Auf Updates prüfen"` and then closes `SettingsForm` before the 8-second `HttpClient` request (`UpdateCheck.cs:23`) completes, resuming after `await` accesses `btn` and calls `MessageBox.Show(this, ...)` on a **disposed `Form`**, throwing `ObjectDisposedException` as an unhandled UI exception that crashes the entire application.
  2. `TrayContext.StartUpdateCheck` (`TrayContext.cs:110-125`) mutates `_pendingUpdateUrl` on a ThreadPool thread (after `.ConfigureAwait(false)`), while `BalloonTipClicked` reads it on the UI thread without `volatile`, and could invoke `_tray.ShowBalloonTip` concurrently with `Quit()`.
  3. `UpdateCheck.cs:37` accepts any `html_url` string from the JSON response and passes it to `Process.Start(new ProcessStartInfo(url) { UseShellExecute = true })` (`SettingsForm.cs:307`, `TrayContext.cs:129`) without validating `Uri.UriSchemeHttps` (defense-in-depth against launching non-HTTP/S shell URIs if response is ever spoofed/compromised).
- **Reproduction / Measurement Method:**
  - Disconnect/throttle GitHub API (`8s` timeout), click `"↻ Auf Updates prüfen"`, and immediately close `SettingsForm`; when the request times out, `MessageBox.Show(this, ...)` runs against the disposed form.
- **Proposed Mitigation:**
  - Guard `if (IsDisposed || Disposing) return;` after `await UpdateCheck.CheckAsync()` (and cancel via `CancellationToken` linked to `FormClosing`).
  - Move `_pendingUpdateUrl` assignment inside `_marshal.BeginInvoke(...)` in `TrayContext.StartUpdateCheck` and check `!_tray` disposal.
  - Validate `Uri.TryCreate(url, UriKind.Absolute, out var uri) && uri.Scheme == Uri.UriSchemeHttps` inside `OpenUrl` before `UseShellExecute = true`.

---

#### <a id="p1-10"></a>P1-10: `EnumerateDisplays()` Swallows All Exceptions & Fails Completely If Any Adapter Output Lacks `IDXGIOutput6`; `MonitorNames` Lacks Buffer-Resize Retry

- **Severity:** P1 (Display enumeration failure / misidentification in clone mode)
- **Locations:**
  - `MirrorEngine.cs:230-250, 500-542`
  - `MonitorNames.cs:36-72`
- **Relevant Code:**
  ```csharp
  // MirrorEngine.cs:238, 515, 539
  var o6 = outp.QueryInterface<IDXGIOutput6>();
  ...
  catch { /* leere Liste = keine Displays ermittelbar */ }
  ```
  ```csharp
  // MonitorNames.cs:41-46, 67
  if (GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, out uint pathCount, out uint modeCount) != 0)
      return map;
  var paths = new DISPLAYCONFIG_PATH_INFO[pathCount];
  var modes = new DISPLAYCONFIG_MODE_INFO[modeCount];
  if (QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, ref pathCount, paths, ref modeCount, modes, IntPtr.Zero) != 0)
      return map;
  ...
  map[gdi] = new MonitorMeta(friendly, path);
  ```
- **Technical Explanation:**
  1. Both `RunSession()` (`line 238`) and `EnumerateDisplays()` (`line 515`) call `outp.QueryInterface<IDXGIOutput6>()` unconditionally. If a virtual display driver, indirect display, or older WDDM driver does not implement `IDXGIOutput6`, `QueryInterface<IDXGIOutput6>()` throws, aborting the entire loop in `EnumerateDisplays()` inside `catch {}` (`line 539`) and returning `[]` (or throwing out of `RunSession()`, leaking `outp` and earlier COM objects).
  2. In `MonitorNames.GetMonitorMeta()`, if a display hotplug changes path counts between `GetDisplayConfigBufferSizes` and `QueryDisplayConfig`, `QueryDisplayConfig` returns `ERROR_INSUFFICIENT_BUFFER` (`122`), and the method immediately returns an empty map without retrying. Additionally, in Windows Duplicate/Clone mode where two physical monitors share one `\\.\DISPLAYx`, `map[gdi] = ...` (`MonitorNames.cs:67`) silently overwrites the first monitor's metadata.
- **Reproduction / Measurement Method:**
  - Attach a virtual/basic display lacking `IDXGIOutput6` (or trigger a display topology change during `QueryDisplayConfig`): `EnumerateDisplays()` drops all subsequent adapters/outputs and returns an empty or truncated list with no log message.
- **Proposed Mitigation:**
  - Use `outp.QueryInterfaceOrNull<IDXGIOutput6>()` with `using var outp`: if `o6 == null`, fall back to `outp.Description` (`DeviceName`, `DesktopCoordinates`, `Hdr = false`) and log the fallback.
  - Loop `GetDisplayConfigBufferSizes` + `QueryDisplayConfig` while return code is `ERROR_INSUFFICIENT_BUFFER (122)` (bounded e.g. 3 attempts).

---

### P2 Findings

#### <a id="p2-01"></a>P2-01: Hot-Path & Timer Allocations (`ToLowerInvariant`, RCW/Wrapper Churn, Cursor Reallocation, 1 Hz `Shell_NotifyIcon`)

- **Severity:** P2 (Avoidable GC pressure & Win32 shell chatter)
- **Locations:**
  - `Renderer.cs:184`, `MirrorConfig.cs:78`
  - `Capture.cs:83, 152, 181-198`
  - `WindowCapture.cs:114, 216, 240`
  - `TrayContext.cs:170-181`
  - `ControlAgent.cs:220`
- **Relevant Code:**
  - `Renderer.cs:184`: `string mode = (cfg.LayoutMode ?? "top_strip").Trim().ToLowerInvariant();` (executed every rendered frame).
  - `MirrorConfig.cs:78`: `Operator?.ToLowerInvariant()` (executed every rendered frame via `cfg.OperatorId` at `Renderer.cs:122`).
  - `Capture.cs:83` & `WindowCapture.cs:114, 240`: `resource!.QueryInterface<ID3D11Texture2D>()` / `surface.As<IDirect3DDxgiInterfaceAccess>()` + `Direct3D11CaptureFrame` wrapper created every frame (`IDirect3DDxgiInterfaceAccess` RCW relies on GC finalization).
  - `Capture.cs:152, 181-198`: `new byte[w * h * 4]`, `GCHandle.Alloc`, `new[] { data }`, and full `_cursorTex`/`_cursorSrv` destroy + recreate on every cursor shape change (even when `w, h` match).
  - `TrayContext.cs:170-181`: `_uiTimer` ticks every 1000 ms and unconditionally assigns `_toggleItem.Text` and `_tray.Text` (calling `Shell_NotifyIcon(NIM_MODIFY)`) even when neither `running` nor `boundPrefix` changed.
  - `ControlAgent.cs:220`: allocates `new JsonSerializerOptions { WriteIndented = false }` on every HTTP response.
- **Technical Explanation:** While GPU bandwidth dominates full-screen rendering, unnecessary managed string/array allocations, un-cached `JsonSerializerOptions`, RCW finalizers (`surface.As<IDirect3DDxgiInterfaceAccess>()`), and 1 Hz `Shell_NotifyIcon` IPC calls increase Gen0/Gen2 churn and finalizer thread activity over multi-hour streams.
- **Reproduction / Measurement Method:** Profile a 60+ FPS session with `dotnet-counters` (`gc-heap-size`, `gen-0-gc-count`, `alloc-rate`) or PerfView `.NET Alloc` sampling.
- **Proposed Mitigation:**
  - Compare `LayoutMode` and `Operator` via `string.Equals(..., OrdinalIgnoreCase)` or cache normalized enum IDs on config load.
  - Reuse `_cursorTex` via `_ctx.UpdateSubresource` when cursor `w`/`h` match and reuse a preallocated `byte[]` buffer.
  - Cache `JsonSerializerOptions` as `static readonly` in `ControlAgent`; guard `_tray.Text` / `_toggleItem.Text` in `TrayContext.RefreshUi()` so Win32 `NotifyIcon` is only updated when state text actually changes.

---

#### <a id="p2-02"></a>P2-02: Frame-Counter Polling (`frame & 31`, `frame & 255`) Couples Disk Stat & DXGI Queries to Loop Cadence

- **Severity:** P2 (Timing coupling / bursts or multi-second lag)
- **Locations:** `MirrorEngine.cs:375-413`
- **Relevant Code:**
  ```csharp
  // MirrorEngine.cs:375, 403
  if ((frame++ & 31) == 0) { var t = SafeWriteTime(); ... }
  if ((frame & 255) == 0) { capture.RefreshSourceState(); ... }
  ```
- **Technical Explanation:** Polling intervals depend on loop iteration rate rather than wall-clock time (`Stopwatch.GetTimestamp()` / `Environment.TickCount64`). Under `vsync = false` or the `WindowCapture` spin ([P0-01](#p0-01)), `File.GetLastWriteTimeUtc` and `_output.Description1` execute thousands of times per second. Conversely, at 24–30 FPS, `256` frames takes 8.5–10.6 seconds before HDR state transitions are noticed (unless `ACCESS_LOST` occurs).
- **Reproduction / Measurement Method:** Toggle HDR on a secondary source at 30 Hz without triggering `ACCESS_LOST`, or run `WindowCapture` with `vsync = false` and trace `File.GetLastWriteTimeUtc` frequency in Process Monitor.
- **Proposed Mitigation:** Replace bitmask frame counters with `Environment.TickCount64` / `Stopwatch` wall-clock intervals (e.g., 250 ms for config mtime, 1000 ms for `RefreshSourceState`), or notify the engine directly when `SettingsForm` / `ControlAgent` saves `mirror_config.json`.

---

#### <a id="p2-03"></a>P2-03: Dead Config Properties (`output_width`, `output_height`) & Divergent Default Config Files

- **Severity:** P2 (Dead feature / user confusion between source build vs installer)
- **Locations:**
  - `MirrorConfig.cs:33, 73-75, 110`
  - `MirrorEngine.cs:326-335`
  - `mirror_config.json:11`
  - `installer/default_config/mirror_config.json:11, 17-23`
  - `README.md:111`, `docs/ARCHITECTURE.md:147`
- **Relevant Code:**
  ```csharp
  // MirrorConfig.cs:73-75
  // 0 = aus dem Ziel-Display ableiten; >0 = Override.
  [JsonPropertyName("output_width")]     public int OutputWidth { get; set; } = 0;
  [JsonPropertyName("output_height")]    public int OutputHeight { get; set; } = 0;
  ```
  ```csharp
  // MirrorEngine.cs:332-335
  else
  {
      x = dst.L; y = dst.T; outW = dst.R - dst.L; outH = dst.B - dst.T; borderless = true;
  }
  ```
- **Technical Explanation:**
  1. `output_width` and `output_height` are declared on `MirrorConfig`, whitelisted in `StructKeys`, and documented in `docs/ARCHITECTURE.md:147`, yet `MirrorEngine.cs` never reads them (`outW`/`outH` always come from `WindowWidth`/`WindowHeight` or `dst.R - dst.L` / `dst.B - dst.T`).
  2. Default `layout_mode` and schema keys diverge across four locations: `MirrorConfig.cs:33` (`"top_strip"`), root `mirror_config.json:11` (`"top_strip"`, missing `capture_mode`/`window_*`/`show_cursor`/`keep_awake`), `installer/default_config/mirror_config.json:11` (`"fit"`, full keys), and `README.md:111` (claims `"fit"` is the default).
- **Reproduction / Measurement Method:** Set `"output_width": 1920, "output_height": 1080` in `mirror_config.json` with `output_mode: "borderless"` on a 4K target display — `mirror.log` still reports `Ausgabe 3840x2160`.
- **Proposed Mitigation:** Either wire `cfg.OutputWidth > 0 ? cfg.OutputWidth : (dst.R - dst.L)` (and height) in `MirrorEngine.cs:334` or remove/deprecate the dead keys; unify `mirror_config.json` and `installer/default_config/mirror_config.json` to a single source of truth matching `MirrorConfig` defaults.

---

#### <a id="p2-04"></a>P2-04: Runtime Shader Compilation on Every Session Init Without Bytecode Cache & Un-disposed Warning Blobs

- **Severity:** P2 (Startup latency / runtime dependency on `d3dcompiler_47.dll` / minor COM leak)
- **Locations:**
  - `Renderer.cs:67-76`
- **Relevant Code:**
  ```csharp
  Compiler.Compile(Shaders.Hlsl, "VSMain", "tonemap.hlsl", "vs_5_0", out var vsBlob, out var vsErr);
  if (vsBlob is null) throw new Exception("VS-Compile: " + (vsErr?.AsString() ?? "unbekannt"));
  ...
  vsBlob.Dispose(); psBlob.Dispose(); pcBlob.Dispose();
  ```
- **Technical Explanation:** Every `Renderer` construction (including every `Restart()` or session recovery) invokes `d3dcompiler_47.dll` at runtime to compile `VSMain`, `PSMain`, and `PSCursor` from HLSL source strings (`Shaders.Hlsl`). Also, `vsErr`, `psErr`, and `pcErr` (`ID3DBlob`) are never `.Dispose()`d when non-null (either on warning or before throwing).
- **Reproduction / Measurement Method:** Measure `new Renderer(...)` duration with `Stopwatch` across repeated restarts, or compile with a shader warning and observe `vsErr` blob lifetime.
- **Proposed Mitigation:** Precompile FXC/DXBC bytecode at build time (or cache compiled bytecode bytes statically in memory across reinits) and wrap `vsErr`/`psErr`/`pcErr` in `using`.

---

#### <a id="p2-05"></a>P2-05: Unsynchronized, Unbounded `mirror.log` Writes & Pervasive Silent `catch { }` Blocks

- **Severity:** P2 (Lost diagnostic logs / difficult field debugging)
- **Locations:**
  - `MirrorEngine.cs:55-60, 458, 539`
  - `SettingsForm.cs:90, 308`, `AppSettings.cs:31, 36`, `Capture.cs:62, 141, 208, 218`, `WindowCapture.cs:82, 83, 99, 127, 144, 161`, `Renderer.cs:259, 265`, `WindowEnum.cs:130, 151`, `MonitorNames.cs:70`, `TrayContext.cs:72, 75, 124, 129, 186-192`, `ControlAgent.cs:73, 83, 87, 185, 204`, `Program.cs:23, 29`, `UpdateCheck.cs:43`, `AppIcon.cs:26`
- **Relevant Code:**
  ```csharp
  // MirrorEngine.cs:55-60
  public void Log(string msg)
  {
      var line = $"[{DateTime.Now:HH:mm:ss}] {msg}";
      Console.WriteLine(line);
      try { File.AppendAllText(LogPath, line + Environment.NewLine); } catch { }
  }
  ```
- **Technical Explanation:**
  1. `Log()` writes concurrently from `MirrorRender`, `MirrorAgent`, and the WinForms UI thread with no `lock`, causing silent `IOException` drops, and appends indefinitely without rotation or date stamps (`HH:mm:ss` only, no `yyyy-MM-dd`).
  2. Writes go to `AppContext.BaseDirectory`, which fails silently (`catch { }`) if extracted into a read-only path (e.g., `Program Files`).
  3. Empty `catch { }` blocks in `SettingsForm.SaveCfg()`, `AppSettings.Save()`, `MirrorEngine.EnumerateDisplays()`, `Capture.Recover()`, and `Program.Main()` erase critical diagnostic context.
- **Reproduction / Measurement Method:** Trigger simultaneous logging from `ControlAgent` and `MirrorRender` or place binary in a read-only folder: log lines and config saves disappear without warning.
- **Proposed Mitigation:** Synchronize log appends behind a dedicated lock + size-capped rotation (e.g., 2 MiB keep-1-backup), include ISO timestamps (`yyyy-MM-dd HH:mm:ss.fff`), fall back to `%LOCALAPPDATA%\RitschyMirror` if `BaseDirectory` is non-writable, and log/surface caught exceptions in `SaveCfg`, `EnumerateDisplays`, and `Recover`.

---

#### <a id="p2-06"></a>P2-06: `web/dock.html` State Sync, Disconnected-Monitor Fallback, and Validation Bugs

- **Severity:** P2 (UX mismatch / broken OBS dock feedback)
- **Locations:**
  - `web/dock.html:114-115, 196-204, 236-275`
- **Relevant Code:**
  ```javascript
  // web/dock.html:236-245, 259-271
  const find = (key, label, idx) => {
    let i = displays.findIndex(d => d.key && d.key === key);
    if (i < 0 && label) { const m = displays.filter(d => d.friendly === label); if (m.length === 1) i = m[0].index; }
    return i >= 0 ? i : (idx < displays.length ? idx : 0);
  };
  ...
  if (!booted) { // Steuerelemente EINMAL aus der Config initialisieren
    booted = true; ...
  }
  ```
- **Technical Explanation:**
  1. `applyStatus` never reads `st.error`, hiding engine errors in OBS dock.
  2. `booted = true` prevents subsequent changes made in `SettingsForm` or other clients from ever updating dock inputs.
  3. `syncMonitorSelection` falls back to `idx` or `0` when `source_key`/`target_key` is disconnected (and compares `key`/`friendly` case-sensitively unlike `MirrorEngine.ResolveSelection`'s `OrdinalIgnoreCase`), misleading the user into believing monitor `0` is configured. `syncWindowSelection` similarly leaves `<select>` on index `0` if the configured window is not open.
  4. `crop_w` / `crop_h` use `min="0.05"` vs `0.01m` in `SettingsForm.cs:241-242`.
  5. `setInterval(poll, 2000)` can queue overlapping `/status` fetches when `ControlAgent` stalls on `/restart`.
- **Reproduction / Measurement Method:** Disconnect saved `target_key`, open `http://localhost:8788/`, and observe `Ziel-Mon.` shows monitor 0 selected instead of disconnected; trigger a startup error and observe no message in the dock.
- **Proposed Mitigation:** Display `st.error` in `#conn` / error banner; sync non-focused controls from `st.config` on updates; inject explicit `"(nicht verbunden)"` option when saved monitor/window is missing; replace `setInterval` with chained `setTimeout` after `poll()` settles.

---

#### <a id="p2-07"></a>P2-07: Packaging & Build Script Inconsistencies (`install.ps1` vs `RitschyMirror.iss`, `SelfContained=false`, Duplicated Helpers)

- **Severity:** P2 (Packaging drift / deployment bugs)
- **Locations:**
  - `install.ps1:27, 43-47, 57-58`
  - `installer/RitschyMirror.iss:36, 84-86, 93`
  - `MirrorTool.csproj:19`
  - `Capture.cs:96-113` vs `WindowCapture.cs:164-179`
  - `MirrorEngine.cs:104-126` vs `SettingsForm.cs:323-340`
- **Relevant Code:**
  - `install.ps1:27, 47, 57`: installs to `%LOCALAPPDATA%\RitschyMirror`, uses `Startup\RitschyMirror.lnk`, and runs unquoted `user=$env:USERNAME`.
  - `installer/RitschyMirror.iss:36, 84`: installs to `%LOCALAPPDATA%\Programs\RitschyMirror` and uses `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
  - `MirrorTool.csproj:19`: `<SelfContained>false</SelfContained>` (only `publish.ps1` passes `--self-contained`).
- **Technical Explanation:** Running `install.ps1` and later the Inno Setup installer creates two separate installations and two separate autostart entries (Startup folder + `HKCU\Run`), contradicting `ROADMAP.md:64`. Furthermore, `install.ps1:57` breaks when `$env:USERNAME` contains a space because `user=$env:USERNAME` is unquoted inside `cmd /c "..."`. Code duplication also exists between `EnsureTarget` (`Capture.cs:96` vs `WindowCapture.cs:164`) and `ResolveSelection` (`MirrorEngine.cs:104` vs `SettingsForm.cs:323`).
- **Reproduction / Measurement Method:** Inspect `install.ps1` vs `installer/RitschyMirror.iss` target paths and autostart targets; test `install.ps1` under a username containing a space (`"First Last"`).
- **Proposed Mitigation:** Align `install.ps1` install directory (`%LOCALAPPDATA%\Programs\RitschyMirror`) and autostart (`HKCU\Run`) with `RitschyMirror.iss`, quote `user="$env:USERNAME"`, and extract shared `EnsureTarget` / `ResolveSelection` helpers.

---

### P3 Findings

#### <a id="p3-01"></a>P3-01: Hardcoded Upstream URLs & Unconditional Startup Network Ping

- **Severity:** P3 (Fork branding / privacy hygiene)
- **Locations:** `AppInfo.cs:8-10`, `UpdateCheck.cs:17`, `TrayContext.cs:105`, `web/dock.html:118`, `installer/RitschyMirror.iss:13-16`
- **Technical Explanation:** `TrayContext` always contacts `https://api.github.com/repos/RitschyRigz/ritschy-mirror/releases/latest` at startup with no opt-out setting (`AppSettings`), and repository links/publisher strings reference the upstream repo directly.
- **Reproduction / Measurement Method:** Inspect outgoing HTTPS traffic on launch via Fiddler / resource monitor.
- **Proposed Mitigation:** Add an `UpdateCheckEnabled` toggle in `AppSettings` and update repository metadata when shipping the fork product.

---

#### <a id="p3-02"></a>P3-02: Minor Code Hygiene (`LastError` Visibility, `SettingsForm` Font Disposal, `WindowEnum` Ambiguous Multi-Window Fallback)

- **Severity:** P3 (Maintainability / edge-case determinism)
- **Locations:** `MirrorEngine.cs:45`, `SettingsForm.cs:97`, `WindowEnum.cs:76`
- **Technical Explanation:**
  - `MirrorEngine.LastError` (`MirrorEngine.cs:45`) is read cross-thread without `volatile` or lock.
  - `SettingsForm.Header()` (`SettingsForm.cs:97`) creates `new Font(Font, FontStyle.Bold)` per section without disposing on form teardown.
  - `WindowEnum.Resolve` (`WindowEnum.cs:76`) picks `sameExe[0]` (alphabetically sorted by title) when multiple windows share an exe and none match the stored title, which can flip targets if a window title changes dynamically.
- **Proposed Mitigation:** Store bold label font once and dispose in `Dispose(bool)`; back `LastError` with `Volatile.Read/Write` or `_gate`; track last active/Z-order match or explicit error when ambiguous.

---

## 4. Diagnostic Improvements & Minimal Non-Destructive Patch Design

The following **minimal, non-destructive diagnostic patches** address invalid source/target selection, disconnected displays, silent startup failures, and rendering/present failures without altering upstream files in this audit branch.

### 4.1 Startup Crash Capture, Single-Instance Focus & Mutex Diagnostics (`Program.cs`)
**Target lines:** `Program.cs:16-35`
```csharp
[System.Runtime.InteropServices.DllImport("user32.dll")]
private static extern bool AllowSetForegroundWindow(int dwProcessId);

private static void Main()
{
    var logPath = Path.Combine(AppContext.BaseDirectory, "mirror.log");
    Application.SetUnhandledExceptionMode(UnhandledExceptionMode.CatchException);
    Application.ThreadException += (_, e) => LogFatal(logPath, "UI-ThreadException", e.Exception);
    AppDomain.CurrentDomain.UnhandledException += (_, e) =>
        LogFatal(logPath, "UnhandledException", e.ExceptionObject as Exception);

    using var mutex = new Mutex(initiallyOwned: true, MutexName, out bool createdNew);
    if (!createdNew)
    {
        try
        {
            AllowSetForegroundWindow(-1); // ASFW_ANY: erlaubt laufender Instanz das Settings-Fenster vorzuholen
            using var ev = EventWaitHandle.OpenExisting(ShowSettingsEvent);
            ev.Set();
        }
        catch (Exception ex)
        {
            LogFatal(logPath, "SecondInstanceSignalFailed", ex);
            MessageBox.Show(
                $"RitschyMirror läuft bereits im Tray, konnte aber nicht aktiviert werden ({ex.Message}).\n" +
                $"Prüfe das Info-Bereich-Symbol (^) neben der Uhr.",
                "RitschyMirror", MessageBoxButtons.OK, MessageBoxIcon.Information);
        }
        return;
    }
    ...
}

private static void LogFatal(string logPath, string kind, Exception? ex)
{
    try
    {
        File.AppendAllText(logPath, $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] FATAL {kind}: {ex}{Environment.NewLine}");
    }
    catch { }
}
```

### 4.2 `Preflight()` Window-Mode Coverage, Same-Display Guard, Error Classification & Enumeration Diagnostics (`MirrorEngine.cs`)
**Target lines:** `MirrorEngine.cs:130-141, 165-175, 223-269, 310-324, 500-542`
1. **Fix `Preflight()` (`MirrorEngine.cs:130-141`)** for `capture_mode == "window"`, missing displays, and `src == dst` self-mirroring:
```csharp
public string? Preflight()
{
    var displays = EnumerateDisplays();
    if (displays.Count == 0)
        return "Keine DXGI-Displays gefunden (siehe mirror.log für Details)";
    var cfg = MirrorConfig.Load(ConfigPath);
    var ids = displays.Select(d => (Key: d.Key, Label: d.Friendly)).ToList();

    var (dstIdx, de) = ResolveSelection(cfg.TargetKey, cfg.TargetLabel, cfg.TargetDisplay, ids, "Ziel");
    if (de.Length != 0) return de;

    if (cfg.ResolveCaptureMode() == "window")
    {
        var (hwnd, we) = WindowEnum.Resolve(cfg.WindowExe, cfg.WindowTitle);
        if (we.Length != 0 || hwnd == IntPtr.Zero)
            return we.Length != 0 ? we : "Kein Fenster ausgewählt";
    }
    else
    {
        var (srcIdx, se) = ResolveSelection(cfg.SourceKey, cfg.SourceLabel, cfg.SourceDisplay, ids, "Quell");
        if (se.Length != 0) return se;
        string mode = cfg.ResolveOutputMode();
        if (srcIdx == dstIdx && mode != "windowed")
            return $"Quell- und Ziel-Monitor sind identisch ({displays[dstIdx].DisplayName}) — '{mode}' würde den eigenen Bildschirm verdecken";
    }
    return null;
}
```
2. **Surface async engine state transitions (`MirrorEngine.cs:45, 165-192`)**:
   - Add `public event Action<string>? StateChanged;` (invoked when `LastError` is set or render loop exits) so `TrayContext` immediately surfaces failures instead of staying silently idle.
   - Inside `RenderThreadMain` `catch (Exception ex)` (`MirrorEngine.cs:165-172`), classify permanent HRESULTs (`UnauthorizedAccessException`, `E_ACCESSDENIED = unchecked((int)0x80070005)`, `DXGI_ERROR_UNSUPPORTED = unchecked((int)0x887A0004)`, `ArgumentException`, shader compile failures) as `SessionResult.Fatal` with actionable diagnostic text (e.g., `"Zugriff verweigert (Ziel-Fenster läuft als Administrator?)"` or `"HDR/FP16-Duplikation vom Treiber nicht unterstützt (DXGI_ERROR_UNSUPPORTED)"`).
3. **Log `EnumerateDisplays()` & handle missing `IDXGIOutput6` (`MirrorEngine.cs:514-539`)**:
   - Replace `outp.QueryInterface<IDXGIOutput6>()` with `outp.QueryInterfaceOrNull<IDXGIOutput6>()` (falling back to `outp.Description` when `null`) and log exceptions inside `EnumerateDisplays` (or add `EnumerateDisplays(out string? diag)` overload) instead of swallowing into an empty list.
4. **Same-display check in `RunSession()` (`MirrorEngine.cs:318`)** matching `Preflight()` so `ControlAgent /start` also returns an immediate `SessionResult.Fatal` with clear `LastError` instead of self-mirroring.

### 4.3 `Present()` & `TrySetExclusiveFullscreen()` Result Diagnostics (`Renderer.cs`)
**Target lines:** `Renderer.cs:249, 256-260`
```csharp
public SharpGen.Runtime.Result Present(bool vsync)
{
    var r = _swapChain.Present(vsync ? 1u : 0u, PresentFlags.None);
    return r;
}

public bool TrySetExclusiveFullscreen(IDXGIOutput? output, out SharpGen.Runtime.Result result)
{
    try
    {
        result = _swapChain.SetFullscreenState(true, output);
        return result.Success;
    }
    catch (Exception ex)
    {
        result = ex.HResult;
        return false;
    }
}
```
In `MirrorEngine.cs:434`:
```csharp
const int DxgiStatusOccluded = 0x087A0001;
var pr = renderer.Present(cfg.Vsync);
if (pr == Vortice.DXGI.ResultCode.DeviceRemoved || pr == Vortice.DXGI.ResultCode.DeviceReset)
{
    Log($"DXGI Device-Loss bei Present: 0x{pr.Code:X8} (Reason=0x{device.DeviceRemovedReason.Code:X8}) → Reinit.");
    sessionResult = SessionResult.Lost;
    break;
}
if (pr.Failure && pr.Code != DxgiStatusOccluded)
{
    Log($"WARN: SwapChain.Present fehlgeschlagen: 0x{pr.Code:X8}");
}
```

### 4.4 Surface `LastError`, First-Run UX, and Disconnected Targets in UI & Dock (`TrayContext.cs`, `SettingsForm.cs`, `ControlAgent.cs`, `web/dock.html`)
1. **`TrayContext.cs:88-93, 102, 170-181`**:
   - Show balloon tip when `AutostartMirror` skips due to `Preflight()` error (`_tray.ShowBalloonTip(6000, "RitschyMirror — Autostart", err, ToolTipIcon.Warning)`).
   - Track `_lastReportedError` in `RefreshUi()`: whenever `!_engine.IsRunning && !string.IsNullOrEmpty(_engine.LastError) && _lastReportedError != _engine.LastError`, display `_tray.ShowBalloonTip(6000, "RitschyMirror — Fehler", _engine.LastError, ToolTipIcon.Error)` and update `_tray.Text` to include error status (within WinForms 63/127-char NotifyIcon limit).
   - On first run (when neither `mirror_config.json` with a saved `source_key`/`target_key` nor `app_settings.json` exists), either show a one-time balloon `"RitschyMirror läuft im Tray — Klick zum Öffnen der Einstellungen"` or open `SettingsForm` so starting the app never appears unresponsive.
   - In `OpenSettings()` (`TrayContext.cs:154`): restore `_settings.WindowState = FormWindowState.Normal` if minimized before `_settings.Activate()`.
2. **`SettingsForm.cs:53-87`**:
   - Add a persistent status/diagnostic label in the bottom bar (or top of `_panel`) polling `_engine.IsRunning` and `_engine.LastError` (plus a disabled/warning badge when `Preflight()` is invalid, e.g., disconnected source/target monitor, missing window, or `src == dst`).
3. **`ControlAgent.cs:126-129`**:
   - Run `_engine.Preflight()` in `POST /start` (requiring `method == "POST"`): if `preflightErr != null`, return HTTP `200` with `StatusObject()` (`running = false`, `error = preflightErr`) — matching `web/dock.html:130` (`if (!r.ok) throw ...` which otherwise triggers `"Agent nicht erreichbar"`), or update `dock.html`'s `api()` to read error JSON before throwing if using `409 Conflict`.
4. **`web/dock.html:236-272`**:
   - In `applyStatus(st)`, render `st.error` visibly in `#conn` (`<span class="err">${escapeHtml(st.error)}</span>`) whenever `st.error` is non-empty.
   - In `syncMonitorSelection` (`line 236-245`), when `key`/`label` is configured but missing from `displays`, prepend a disabled `<option value="">⚠ Nicht verbunden: ...</option>` and set `selectedIndex = 0` instead of silently selecting display `0`.
