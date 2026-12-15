"""Run omission, tampering and provenance controls against the actual candidate manifest."""
import copy
from pathlib import Path
import sys
import tempfile

from assurance_manifest import assemble, read, validate, CATALOG


def refuses(call):
    try:
        call()
    except (ValueError, KeyError):
        return
    raise AssertionError("invalid evidence was accepted")


def main():
    directory, tag, commit, run = sys.argv[1:]
    source = Path(directory)
    evidence = read(source / "assurance-evidence.json")
    expected = read(source / "assurance-manifest.json")
    cat = read(CATALOG)
    for edit in [
        lambda d: d.pop("auth"),
        lambda d: d["protocol"]["cases"].pop(),
        lambda d: d["protocol"]["cases"].append(d["protocol"]["cases"][0]),
        lambda d: d["review"].update(commit="0"*40),
        lambda d: d["formal"]["verdicts"].clear(),
        lambda d: d["protocol"]["cases"][0].update(billing_receipts=900),
        lambda d: d["auth"]["cases"][0].update(http_status=[]),
        lambda d: d["mutation-veil-vault"]["outcomes"].pop(next(iter(d["mutation-veil-vault"]["outcomes"]))),
        lambda d: d["security"]["results"].pop("codeql/rust"),
    ]:
        damaged = copy.deepcopy(evidence)
        edit(damaged)
        refuses(lambda: validate(damaged, commit, cat))
    with tempfile.TemporaryDirectory() as temp:
        staged = Path(temp)
        for name in expected["assets"]:
            (staged / name).symlink_to((source / name).resolve())
        def rebuild():
            return assemble(staged,tag,commit,int(run),expected["run_attempt"],evidence,
                            expected["source_ref"])
        assert rebuild() == expected
        target = staged / "SHA256SUMS"
        target.unlink()
        target.write_text("wrong\n")
        refuses(rebuild)
        target.unlink()
        target.symlink_to((source / "SHA256SUMS").resolve())
        report = staged / "provider-replay.md"
        report.unlink()
        report.write_text("tampered")
        assert rebuild() != expected
    print("Evidence inventory, revision, verdict and digest controls passed.")


if __name__ == "__main__":
    main()
