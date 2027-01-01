"""Linux regression. Replacing a running build must not redirect the PDF worker."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def main():
    if not sys.platform.startswith("linux"):
        raise SystemExit("This regression needs Linux procfs")
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        exe = Path(tmp) / "ipc"
        shutil.copy2(ROOT / "target/debug/examples/ipc", exe)
        with subprocess.Popen(
            [exe], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
        ) as proc:

            def invoke(**data):
                print(json.dumps(data), file=proc.stdin, flush=True)
                result = json.loads(proc.stdout.readline())
                assert "Ok" in result, result.get("Err")
                return result["Ok"]

            try:
                workspace = invoke(
                    op="create", name="Lab", demo=False, request_id="one"
                )
                # Simulate a concurrent relink. The new pathname must never be executed.
                exe.unlink()
                exe.write_text("stale path")
                check = invoke(
                    op="import_preview",
                    workspace=workspace["id"],
                    options=dict(
                        format="paper_pdf",
                        paper=dict(
                            title="Time Windows for Cloud Change Reviews",
                            arxiv="2612.99999v2",
                            retain_text=True,
                        ),
                    ),
                )
                (article,) = check["sample"]["articles"]
                assert article["pages"] == 2 and "check_columns" in article["warnings"]
            finally:
                proc.stdin.close()
        assert proc.returncode == 0
        print(
            "PASS isolated PDF parser used the running image after a simulated rebuild"
        )


if __name__ == "__main__":
    main()
