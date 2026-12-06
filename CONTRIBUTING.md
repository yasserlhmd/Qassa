# Contributing to Qassa

Thank you for wanting to help! Qassa is a small hobby project in early testing, so every kind of help counts, and you don't need to write code to contribute.

## Ways to help

- **Test it and report problems.** This is the most useful thing right now. See [Reporting a problem](docs/troubleshooting.md#reporting-a-problem).
- **Tell us what confuses you.** Qassa is made for people who have never edited video. If a button name or a screen is unclear, that's a bug. Running the first-click test (Ctrl+Shift+T in the editor) and sharing the result file helps a lot.
- **Check Arabic.** Report caption mistakes for your dialect, or interface text that sounds unnatural.
- **Improve the docs and translations.** Fix a typo, make a guide clearer, or translate a guide.
- **Write code.** See below.

## Before you start on code

Open an issue first for anything bigger than a small fix, so we can agree on the approach. Please read [docs/UX.md](docs/UX.md): every feature follows those rules (plain words, no settings up front, everything undoable, Arabic first-class).

## Build and test

See [docs/development.md](docs/development.md) for the full setup. In short:

```sh
# engine tests
cargo test --release --workspace --exclude qassa-desktop

# interface
cd apps/desktop
pnpm install
pnpm test        # unit tests
pnpm e2e         # end-to-end tests of the real app (no model downloads needed)
pnpm tauri dev   # run the app
```

## How the code is organised

- `crates/qassa-timeline`: the project document. **Every change to a video is a typed, validated, undoable command.** The buttons and Ask Qassa use the same commands. New editing features start here.
- `crates/qassa-engine`: preview, captions drawing, audio mixing, export. Preview and export share the same drawing code, so what you see is what you get.
- `crates/qassa-speech`, `qassa-director`, `qassa-think`, `qassa-matte`, `qassa-music`: AI and generators.
- `apps/desktop`: the Tauri app. UI text lives in `apps/desktop/src/i18n.ts` (English and Arabic).

More in [docs/how-it-works.md](docs/how-it-works.md).

## Guidelines

- **Tests:** add unit tests for logic and, for new screens, an end-to-end test in `apps/desktop/e2e/`.
- **Plain words:** UI text is short and written for beginners. Add every new string in **both** English and Arabic in `i18n.ts`.
- **Right-to-left:** check new screens in Arabic. The timeline always stays left to right.
- **Free and open only:** dependencies and AI models must have open licences compatible with GPL-3.0, and AI must run on the user's computer by default. Avoid models with non-commercial licences.
- **Honest AI labels:** only call something "AI" if it runs a model.
- **Privacy:** never send sound or picture off the computer. Text may be sent only to a service the user set up themselves.
- **Commits:** small and focused, with a message that says what changed for the user.

## Licence

Qassa is licensed under GPL-3.0-or-later. By contributing, you agree that your contribution is licensed the same way, together with the app-store permission in [LICENSE-APPSTORE.md](LICENSE-APPSTORE.md).

<!-- TODO: add a code of conduct (e.g. Contributor Covenant) and issue/PR templates when the repository is public. -->
