---
search_title: "Write and verify a developer guide | VEIL SDK"
description: "Write an SDK tutorial or reference page, check its examples, and preview the MkDocs site before publishing to GitHub Pages."
---

# Write and review a VEIL guide

Start a documentation change with a reader and a finish condition. For a provider integration, a useful finish condition is “An application engineer can bind a versioned secret to a field and verify which value the browser received.” That gives the writer an example to build and the reviewer an outcome to test.

## Choose the page by the reader’s question

| Reader’s question | Page and editorial approach |
| --- | --- |
| Can I see one successful handoff? | Give the reader a small, repeatable tutorial with synthetic data and observable output. |
| How do I integrate or run this? | Write a task guide. State the starting directory, dependencies, and success condition. |
| Which versions, types, and errors does this provider support? | Update the provider reference. Keep the exact identifiers and the provider’s own source together. |
| Why does VEIL check the grant twice? | Explain the decision using one sequence of events and the failure it handles. |

This division follows Daniele Procida’s Diátaxis framework. [Diátaxis](https://diataxis.fr/)

Use the portal’s field labels when documenting an example. For general guides, choose a task such as looking up a case or signing in to a supplier portal. When citing a healthcare experiment, name the fixture, the population, and the result it measured.

## Draft a procedure

1. Name the action in the heading. “Run the provider gym” tells the reader what they can do.
2. Put the working directory and prerequisites before the first command. Identify example names and the values the reader supplies.
3. Pair each important action with an observable result. For a fill, show how to inspect the destination field. A judge returning `Done` establishes only that the judge chose to finish.
4. Document recovery where the reader makes the decision. For single-use grants, say whether the failed attempt reached release and whether another authorized attempt is possible.

The Google developer documentation guide pairs actions with context and results. Microsoft’s style guide uses parallel task headings and one main action per step. [Google procedure guidance](https://developers.google.com/style/procedures) · [Microsoft step-by-step guidance](https://learn.microsoft.com/en-us/style-guide/procedures-instructions/writing-step-by-step-instructions)

## Review the change as a team

| Reviewer | What to verify |
| --- | --- |
| Writer | Follow the page from its stated starting directory. Check that every placeholder has a meaning and every cross-reference opens the intended page. |
| SDK or provider maintainer | Compile the Rust example against the facade and named feature. Check version selection, credential source, and error behavior against the implementation and the provider contract. |
| Test or operations reviewer | Run the documented command. Record the outcome, the environment it exercised, and any hosted behavior that still needs validation. |

For example, replace “Google Cloud authentication is verified” with “The official Google CLI fetched version 1 from a local Secret Manager emulator and Chrome received the expected fixture value.” The latter claim names the client, environment, and observation a reviewer can reproduce.

## Preview the documentation

From the repository root, build with the pinned MkDocs tooling.

```sh
./sdk/scripts/build_docs.sh
```

The requirements file pins the complete docs environment with package hashes. When updating the builder or its extensions, edit `sdk/docs-requirements.in` and regenerate the requirements before running the strict build.

```sh
uv pip compile --upgrade --python 3.13 --universal --no-emit-index-url --generate-hashes sdk/docs-requirements.in -o sdk/docs-requirements.txt
```

Serve the generated pages from the repository root, then open `http://127.0.0.1:8000/` in a browser.

```sh
python3 -m http.server 8000 --bind 127.0.0.1 --directory sdk/target/mkdocs
```

Edit the Markdown under `sdk/docs/` and update `mkdocs.yml` when adding a page to the navigation.

## Resolve documentation drift

Run `./sdk/scripts/build_docs.sh` from the repository root to build the site and check its rendered links, assets, page anchors and architecture source listings. Each source listing must match its linked file, and each named jump target must occur in that listing. A failing check names the page and reference to repair.

The current provider table comes from the gym’s report definitions. When those change, update the release assurance inventory and architecture adapter sections, run `python3 sdk/scripts/docs_drift.py --write`, then rebuild and commit the Markdown diff. Archived reports keep their original inventory.

To check a deployed commit, check out that revision and run `./sdk/scripts/build_docs.sh --live`. It compares the public HTML, search index and assistant guide index against the build. Pages runs this check after publishing and weekly against `main`. If a scheduled check finds stale pages, inspect the failed URLs and rerun the Pages workflow on `main` to rebuild and publish.

## Publish on GitHub Pages

In the repository’s **Settings → Pages**, select **GitHub Actions** as the build source. The Pages workflow builds the same MkDocs site when a change reaches `main`. To publish the current revision again, run **Build and deploy VEIL documentation** from the Actions tab. Local previews and published project pages use relative links.

The shared template lives in `sdk/docs-theme/`. The VEIL mark, diagrams, self-hosted fonts, and palette live in `sdk/docs/assets/`. Violet identifies information available to the judge. Copper identifies the protected value. Label both in diagrams so readers can follow the paths without relying on color.

On the architecture page, each VEIL check icon links to the named assertion and its reproduction command. Update the dated result after rerunning the provider gym. The provider marks identify their adapters. The artwork comes from the [AWS Architecture Icons](https://aws.amazon.com/architecture/icons/), [Google Cloud Secret Manager console icon](https://cloud.google.com/icons), [HashiCorp Flight Vault icon](https://github.com/hashicorp/design-system/blob/329ce151fb2cef87429bfa159d1e0a56d07d7d49/packages/flight-icons/svg-original/vault-color-24.svg), [OpenBao artwork](https://github.com/openbao/artwork), and [Cloudflare Secrets Store icon](https://github.com/cloudflare/cloudflare-docs/blob/production/src/icons/secrets-store.svg).

## Maintain a component walkthrough

Keep each component page under `sdk/docs/architecture/`. Link to it from the architecture index and, for components in the animated diagram, from the corresponding SVG node. Describe the input, decision branches, and observable output. Include an executable check and its working directory.

Source disclosures use `pymdownx.snippets` inside fenced code blocks. Give the directive a path relative to the repository root. The strict build reads that checkout and fails for missing files. The disclosure’s `data-symbols` names literal definition fragments for the source navigator. When adding a source directory outside the existing Pages workflow filters, include it in the workflow so edits rebuild the published code.

## Check search and social previews

Set `search_title` and `description` in each guide’s Markdown front matter. Describe the question a reader can answer on that page. The template uses these values for search snippets, link previews, and structured data. The site also publishes a [guide index for assistants](https://copyleftdev.github.io/veil-sdk/llms.txt) and a [sitemap](https://copyleftdev.github.io/veil-sdk/sitemap.xml).

Share a guide’s canonical Pages URL to use its large-image preview. The PNGs are available separately for posts: [overview card](assets/social/overview.png), [capabilities and private outputs card](assets/social/capabilities.png), [architecture card](assets/social/architecture.png), and [repository card](assets/social/repository.png). To configure the preview for links to the GitHub repository itself, upload the 1280 × 640 repository card under **Settings → General → Social preview**.

## Maintain the security badges

Use GitHub’s workflow badge URL and link it to the run history with the same filters. The testing page and repository README share these links. [GitHub workflow badges](https://docs.github.com/en/actions/how-tos/monitor-workflows/add-a-status-badge)

The tool icons are served from `assets/security/`. Code scanning and release verification use GitHub’s Octicons with the included MIT notice. OSV-Scanner supplies the light-background icon. The rainbow badge is the one linked by zizmor’s maintainers. [Primer Octicons](https://github.com/primer/octicons) · [OSV-Scanner artwork](https://github.com/google/osv-scanner/tree/02f96a40691c2d155fdda799af436e111231e365/docs/images) · [zizmor badge](https://github.com/zizmorcore/zizmor#readme)
