[CmdletBinding()]
param([ValidateRange(1000,1000000)][int]$Packets=100000)
$ErrorActionPreference='Stop'
$repository=(Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$scratch=Join-Path $repository '.tmp\packet-codec-benchmark'
New-Item -ItemType Directory -Path (Join-Path $scratch 'src') -Force | Out-Null
$utf8=[Text.UTF8Encoding]::new($false)
$baseline='3b56162'
Push-Location $repository
try {
    $old=(& git show "${baseline}:spikes/naqex-mirror/src/transport.rs") -join "`n"
    if($LASTEXITCODE -ne 0){throw 'Cannot read the committed comparison baseline.'}
} finally {Pop-Location}
$oldMeasure=@'

pub fn measure(iterations:u64)->Result<f64,String>{
    let key=[17u8;32];
    let mut decoder=Decoder::new(key)?;
    let mut encoder=Encoder::new(&decoder.auth,&key,decoder.challenge)?;
    let block=PcmBlock{samples:[0.25;BLOCK_SAMPLES],frames:BLOCK_FRAMES};
    let start=Instant::now();
    for _ in 0..iterations {
        let packet=std::hint::black_box(encoder.encode(std::hint::black_box(&block))?);
        std::hint::black_box(decoder.decode(std::hint::black_box(&packet),Instant::now())?);
    }
    Ok(start.elapsed().as_secs_f64()*1e6/iterations as f64)
}
'@
$newMeasure=@'

pub fn measure(iterations:u64)->Result<f64,String>{
    let block=PcmBlock{samples:[0.25;BLOCK_SAMPLES],frames:BLOCK_FRAMES};
    let start=Instant::now();
    for sequence in 0..iterations {
        let packet=std::hint::black_box(encode_packet(1,sequence,std::hint::black_box(&block)));
        std::hint::black_box(decode_packet(std::hint::black_box(&packet)).ok_or("decode failed")?);
    }
    Ok(start.elapsed().as_secs_f64()*1e6/iterations as f64)
}
'@
[IO.File]::WriteAllText((Join-Path $scratch 'src\legacy.rs'),$old+$oldMeasure,$utf8)
[IO.File]::WriteAllText((Join-Path $scratch 'src\direct.rs'),[IO.File]::ReadAllText((Join-Path $repository 'spikes\naqex-mirror\src\transport.rs'))+$newMeasure,$utf8)
Copy-Item -LiteralPath (Join-Path $repository 'spikes\naqex-mirror\src\pcm.rs') -Destination (Join-Path $scratch 'src\pcm.rs')
$manifest=@'
[package]
name="naqex-packet-codec-benchmark"
version="0.0.0"
edition="2021"
[dependencies]
serde={version="=1.0.229",features=["derive"]}
serde_json="=1.0.154"
windows={version="=0.58.0",features=["Win32_Foundation","Win32_Security_Cryptography"]}
[profile.release]
opt-level=3
lto="thin"
codegen-units=1
'@
[IO.File]::WriteAllText((Join-Path $scratch 'Cargo.toml'),$manifest,$utf8)
$main=@'
#![allow(dead_code)]
mod pcm;mod legacy;mod direct;
fn main(){
    let n:u64=std::env::args().nth(1).unwrap().parse().unwrap();
    legacy::measure(1000).unwrap();direct::measure(1000).unwrap();
    let mut old=Vec::new();let mut new=Vec::new();
    for trial in 0..3{
        if trial%2==0{old.push(legacy::measure(n).unwrap());new.push(direct::measure(n).unwrap());}
        else{new.push(direct::measure(n).unwrap());old.push(legacy::measure(n).unwrap());}
    }
    println!("{}",serde_json::json!({"packets_per_trial":n,"trials":3,"unit":"microseconds per encode/decode pair","legacy_us":old,"direct_us":new}));
}
'@
[IO.File]::WriteAllText((Join-Path $scratch 'src\main.rs'),$main,$utf8)
Push-Location $scratch
try {
    cargo +stable-x86_64-pc-windows-gnu build --release --offline
    if($LASTEXITCODE -ne 0){throw 'Codec benchmark failed to build.'}
    & (Join-Path $scratch 'target\release\naqex-packet-codec-benchmark.exe') $Packets
    if($LASTEXITCODE -ne 0){throw 'Codec benchmark failed.'}
} finally {Pop-Location}
