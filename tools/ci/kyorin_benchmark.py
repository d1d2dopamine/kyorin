"""Run the real mobile report and renderer wait tests outside the Android workspace."""
from pathlib import Path
import os
import shutil
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[2]


def packages(lock):
    return {
        (p["name"], p["version"], p.get("source"), p.get("checksum"))
        for p in tomllib.loads(lock.read_text())["package"]
    }


def main():
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        # Cargo prunes unrelated workspace packages. Reject any new dependency
        # or changed checksum before compiling, then enforce the reduced lock.
        lock = work / "Cargo.lock"
        shutil.copyfile(ROOT / "Cargo.lock", lock)
        allowed = packages(lock)
        (work / "Cargo.toml").write_text(f"""
[workspace]
[package]
name = "kyorin-benchmark-tests"
version = "0.1.0"
edition = "2024"
[lib]
path = "{Path(__file__).resolve().with_suffix('.rs').as_posix()}"
[dependencies]
regex = "1"
serde = {{ version = "1", features = ["derive"] }}
serde_json = {{ version = "1.0.151", features = ["raw_value"] }}
chrono = {{ version = "0.4.42", default-features = false, features = ["clock", "std"] }}
zip = {{ version = "9.1.3", default-features = false, features = ["deflate-flate2-zlib-rs"] }}
[profile.test]
debug = 0
""")
        subprocess.run(["cargo", "update", "--workspace", "--quiet"], cwd=work, check=True)
        unexpected = packages(lock) - allowed - {("kyorin-benchmark-tests", "0.1.0", None, None)}
        if unexpected:
            raise SystemExit(f"Benchmark dependencies outside root Cargo.lock: {unexpected}")
        subprocess.run(["cargo", "test", "--locked", "--lib"], cwd=work, check=True,
                       env={**os.environ, "TMPDIR": tmp})


if __name__ == "__main__":
    main()
