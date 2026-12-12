# /// script
# requires-python = ">=3.10"
# dependencies = ["testcontainers==4.13.3"]
# ///
"""Run the protocol gym in disposable containers. Requires Docker and uv."""
from contextlib import ExitStack
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
from uuid import uuid4

from testcontainers.core.container import DockerContainer

SDK = Path(__file__).resolve().parents[1]
GYM = SDK / "scripts/protocol_gym"


def main():
    with ExitStack() as stack:
        context = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="veil-protocol-")))
        # Stage only build inputs. Cargo targets and local credentials stay outside the context.
        shutil.copytree(GYM, context, dirs_exist_ok=True, ignore=shutil.ignore_patterns("__pycache__"))
        for name in ("Cargo.toml", "Cargo.lock"):
            shutil.copy2(SDK / name, context)
        shutil.copytree(SDK / "crates", context / "crates", ignore=shutil.ignore_patterns("target"))
        shutil.copytree(SDK / "bindings/python/veil", context / "veil",
                        ignore=shutil.ignore_patterns("__pycache__"))
        image = "veil-protocol-gym:" + uuid4().hex
        subprocess.run(["docker", "build", "--quiet", "--tag", image, str(context)],
                       stdout=subprocess.DEVNULL, check=True)
        stack.callback(subprocess.run, ["docker", "image", "rm", image],
                       stdout=subprocess.DEVNULL, check=True)
        fixture = stack.enter_context(DockerContainer(image).with_kwargs(network_mode="none")
                                      .with_command(["python", "fixture.py"]))
        network = "container:" + fixture.get_wrapped_container().id
        runner = stack.enter_context(DockerContainer(image).with_kwargs(network_mode=network)
                                     .with_command(["sleep", "infinity"]))
        # An overall deadline also bounds teardown when a protocol peer stalls.
        result = subprocess.run(["docker", "exec", runner.get_wrapped_container().id,
                                 "python", "scenarios.py"], capture_output=True, timeout=150)
        if result.returncode:
            raise SystemExit(result.stderr.decode().strip() or "Protocol gym failed")
        report = json.loads(result.stdout)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
