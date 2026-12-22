## Summary

<!-- What does this PR change, and why? Link related issues with "Closes #123". -->

## Type of change

- [ ] Bug fix
- [ ] New feature
- [ ] Documentation / repo infrastructure
- [ ] Refactor / performance
- [ ] Tests only
- [ ] Breaking change (describe impact below)

## What changed

<!-- Bullet list of the concrete changes. For UI changes, include before/after screenshots. -->

-
-

## How it was tested

<!-- Commands you ran and their outcome. Be explicit about what you could not verify. -->

- [ ] `npm --prefix frontend run typecheck`
- [ ] `npm --prefix frontend test`
- [ ] `npm --prefix frontend run build`
- [ ] `cargo test --workspace --exclude laflix-desktop --locked`
- [ ] `cargo check -p laflix-desktop` (with `frontend/dist` built)
- [ ] Manual check (describe below)
- [ ] Not applicable (docs-only)

## Screenshots / recordings (UI changes)

<!-- Drag images here. Real UI only; no mock-ups passed off as verified output. -->

## Honest limitations / follow-ups

<!-- New limitations, deferred work, settings that only apply after restart, OSes you could not verify, etc. -->

## Checklist

- [ ] I read `CONTRIBUTING.md` and `CODE_OF_CONDUCT.md`.
- [ ] I updated docs (`docs/API.md`, `docs/ADDONS.md`, `docs/PROVIDERS.md`, `docs/PLAYBACK.md`, `docs/IMPLEMENTATION_STATUS.md`, `CHANGELOG.md`) where behaviour changed.
- [ ] I did not add bundled content, telemetry, torrent upload/seeding, or new network calls that bypass `laflix-security`.
- [ ] New external requests are bounded (timeouts + response caps) and fail closed.
- [ ] Tests were added or updated for the changed behaviour.
- [ ] No unrelated files were reformatted or deleted.
