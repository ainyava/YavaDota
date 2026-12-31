"""Package an existing release with local voice assets, never user preferences."""
import argparse
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED

parser = argparse.ArgumentParser()
parser.add_argument("platform", choices=["windows", "linux"])
parser.add_argument("assets", type=Path, help="directory with ASR, Kokoro and runtime files")
args = parser.parse_args()
windows = args.platform == "windows"
release = Path("target/x86_64-pc-windows-gnu/release" if windows else "target/release")
files = [release / ("yava-dota.exe" if windows else "yava-dota")]
files.extend(map(Path, ["README.md", "LICENSE", "gamestate_integration_yava.cfg"]))
required = ["en-ru-uk.tzf", "silero_vad.onnx", "kokoro-v1.0.int8.onnx", "voices-v1.0.bin"]
required += (["onnxruntime.dll", "onnxruntime_providers_shared.dll", "ffmpeg.exe"]
             if windows else ["libonnxruntime.so"])
for name in required + ["ONNXRuntime-LICENSE", "ThirdPartyNotices.txt"]:
    source = next((p / name for p in (release, args.assets) if (p / name).is_file()), None)
    if source:
        files.append(source)
    elif name in required:
        parser.error(f"Missing asset {name}")
archive = Path(f"target/yava-dota-{args.platform}-x64.zip")
with ZipFile(archive, "w", ZIP_DEFLATED, compresslevel=1) as bundle:
    for source in files:
        bundle.write(source, "yava-dota/" + source.name)
with ZipFile(archive) as bundle:
    bad = bundle.testzip()
    if bad:
        raise ValueError(f"Corrupt archive member {bad}")
print(archive)
