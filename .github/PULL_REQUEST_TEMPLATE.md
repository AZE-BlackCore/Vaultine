## Summary

<!-- What changed and why? Link issues with "Closes #123". -->

## How it was verified

- [ ] `pwsh -NoProfile -File scripts/preflight.ps1` passes (or `-SkipAudit` offline)
- [ ] UI changes include screenshots (light / dark if relevant)
- [ ] New or changed user-visible text is translated in both Chinese and English (desktop `src/i18n/`, extension `extension/i18n.js` + `_locales/`)

## Checklist

- [ ] Branch is based on `dev` and this PR targets `dev`
- [ ] Commits follow Conventional Commits
- [ ] `README.md` and `README.en.md` updated if behavior, limitations or version changed
- [ ] Security-relevant changes update `docs/04-安全审计.md` and add tests
- [ ] No real vaults, tokens, credentials or personal data in code, tests or screenshots
- [ ] If version changed, every version reference and `CHANGELOG.md` is updated consistently