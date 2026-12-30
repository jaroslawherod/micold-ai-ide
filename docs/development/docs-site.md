# The documentation site

<https://jaroslawherod.github.io/micold-ai-ide/> is this `docs/` directory, rendered with mdBook. A
workflow (`.github/workflows/pages.yml`) publishes it from a release tag. The tooling is in `site/`; its
map is [`site/README.md`](https://github.com/jaroslawherod/micold-ai-ide/blob/main/site/README.md).

## Build it

```bash
site/build.sh --no-media     # prose and theme work
mise run site-build          # everything the publication does
mise run site-check          # the checks alone
```

`site/build.sh` emits the theme from the design tokens, stages `docs/` into `site/build/src` (substituting
the version and download links), renders and checks. `site/media.toml` declares no media.

## The checks

| Check | When | Catches |
|---|---|---|
| `site/checks/page-set.sh` | pull request | a page missing from `SUMMARY.md`, a missing file, a literal value in `site.css` |
| `site/checks/media-references.sh` | pull request | a media directive with no manifest entry, or the reverse |
| `site/checks/links.sh --sources` | pull request | a broken internal link or anchor |
| built-site checks | before deploy | broken links, accessibility, media budget |

## Publishing and failures

Publication runs when a release is published. To republish without a release, run the `pages` workflow by
hand with the tag. A failed publication leaves the site as it was; fix the cause and rerun. A daily check
reports a site that is behind the latest release. Fonts are shipped whole, so no reader request goes to a
third party.
