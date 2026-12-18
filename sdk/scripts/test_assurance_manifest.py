"""Run omission, tampering and provenance controls against the actual candidate manifest."""
import copy
from pathlib import Path
import sys
import tempfile

from assurance_manifest import assemble, read, validate, validate_browser, validate_email, validate_email_cascade, validate_post_submit, CATALOG


def refuses(call):
    try:
        call()
    except (ValueError, KeyError):
        return
    raise AssertionError("invalid evidence was accepted")


def check_browser_controls(report, params, revision, post_submit):
    validate_browser(report, params, revision)
    for edit in [
        lambda r: r.update(generator=1),
        lambda r: r["schedules"].pop(),
        lambda r: r["schedules"][0].pop("field_type"),
        lambda r: r["schedules"][0].update(field_type="text"),
        lambda r: r["schedules"][0].update(paired_transcripts_equal=False),
        lambda r: r["schedules"][-1].update(row=96),
        lambda r: r["schedules"][0].update(field_receipts_per_run=True),
    ]:
        damaged = copy.deepcopy(report)
        edit(damaged)
        refuses(lambda: validate_browser(damaged, params, revision))
    refuses(lambda: validate_browser(report, dict(params, topology="delayed-browser-echo"), revision))
    validate_post_submit(post_submit, params["seed"], revision)
    for edit in ({"projected_capture_turns": 0}, {"capture_phases": []}, {"runs": 2}, {"requests_per_run": 3}, {"paired_transcripts_equal": False}, {"seed": ""},
                 {"revision": ""}, {"raw_banner": "unexpected capture"}):
        refuses(lambda: validate_post_submit(dict(post_submit, **edit), params["seed"], revision))



def check_email_controls(report, revision):
    verdicts = read(CATALOG)["email-verdicts"]
    validate_email(report, revision, verdicts)
    for edit in [
        lambda r: r["cases"].pop(),
        lambda r: r["cases"].append(r["cases"][0]),
        lambda r: r["cases"][0].update(private_matches=1),
        lambda r: r["cases"][0].update(raw_probability=0.0, projected_probability=0.0),
        lambda r: r["cases"][0].update(raw_probability=0.99, projected_probability=0.8),
        lambda r: r["pairs"].update(label=7),
        lambda r: r["controls"].pop(),
        lambda r: r.update(revision="0" * 40),
        lambda r: r.update(body="unexpected content"),
    ]:
        damaged = copy.deepcopy(report)
        edit(damaged)
        refuses(lambda: validate_email(damaged, revision, verdicts))


def check_email_cascade_controls(report, revision, tier):
    verdicts = read(CATALOG)["email-verdicts"]
    validate_email_cascade(report, revision, verdicts, tier)
    for edit in [
        lambda r: r["cases"].pop(),
        lambda r: r["cases"][0].update(hops_per_run=1),
        lambda r: r["cases"][0].update(paired_transcripts_equal=False),
        lambda r: r["cases"][0].update(max_probability_delta=0.051),
        lambda r: r["controls"].update(**{"private-echo": "receive"}),
        lambda r: r.update(tier="standard" if tier == "deep" else "deep"),
        lambda r: r.update(revision="0" * 40),
    ]:
        damaged = copy.deepcopy(report)
        edit(damaged)
        refuses(lambda: validate_email_cascade(damaged, revision, verdicts, tier))


def main():
    directory, tag, commit, run = sys.argv[1:]
    source = Path(directory)
    evidence = read(source / "assurance-evidence.json")
    expected = read(source / "assurance-manifest.json")
    cat = read(CATALOG)
    for edit in [
        lambda d: d.pop("auth"),
        lambda d: d.pop("post-submit"),
        lambda d: d.pop("email"),
        lambda d: d.pop("email-cascade"),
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
    if sys.argv[1:2] == ["--browser"]:
        check_browser_controls(read(Path(sys.argv[2])), read(Path(sys.argv[3])), sys.argv[4], read(Path(sys.argv[5])))
    elif sys.argv[1:2] == ["--email-only"]:
        check_email_controls(read(Path(sys.argv[2])), sys.argv[3])
    elif sys.argv[1:2] == ["--email-cascade"]:
        check_email_cascade_controls(read(Path(sys.argv[2])), sys.argv[3], sys.argv[4])
    else:
        main()
