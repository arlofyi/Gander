# Bundled fonts

The host's windows draw with Inter (text) and JetBrains Mono (paths, sizes, codes). Both are
licensed under the SIL Open Font License 1.1; the licence texts sit next to the fonts and are
repeated in `THIRD-PARTY-NOTICES.txt` (`cargo xtask notices`) and in the Linux release archive,
where they are plain files at the top level of `gander-<version>/` (`Inter-LICENSE.txt` and
`JetBrainsMono-OFL.txt`): the self-update refuses sub-folders. The files are embedded with `include_bytes!` in `src/ui/theme.rs`; nothing is read
from the system at run time.

| File | Family and weight | Source | Version | SHA-256 |
| --- | --- | --- | --- | --- |
| `Inter-Regular.ttf` | Inter 400 | github.com/rsms/inter, release 4.1, `extras/ttf/` | 4.1 (font `Version 4.001`) | `40d692fce188e4471e2b3cba937be967878f631ad3ebbbdcd587687c7ebe0c82` |
| `Inter-Medium.ttf` | Inter 500 | same | same | `97ad806f526e41546d46365bb3a393145f75b7b1568913db74549ad8b8dba872` |
| `Inter-SemiBold.ttf` | Inter 600 | same | same | `78a843fade9d4612a5567302fb595b56976eb5fcebf4fea5a5912d638bafcde3` |
| `JetBrainsMonoNL-Regular.ttf` | JetBrains Mono NL 400 | github.com/JetBrains/JetBrainsMono, release 2.304, `fonts/ttf/` | 2.304 | `fb3b2575d7b0657359707993288f12a7360344d39387bb26050e276d61f6bd2a` |
| `JetBrainsMonoNL-Medium.ttf` | JetBrains Mono NL 500 | same | same | `44099e1efefba55637e0abbbf8dd3f526e59523345888a257bb01d39df4af74c` |
| `Inter-LICENSE.txt` | OFL 1.1 text for Inter | same as Inter | same | `262481e844521b326f5ecd053e59b98c8b2da78c8ee1bdbb6e8174305e54935a` |
| `JetBrainsMono-OFL.txt` | OFL 1.1 text for JetBrains Mono | same as JetBrains Mono | same | `30f0c136e3c88e422d0791acd97238870f9054a9729bc34cf2ff0d4ed8cac4ad` |

Notes:

- "NL" is the no-ligature build of JetBrains Mono (smaller; egui does not shape ligatures anyway).
- Static weights only. egui cannot pick the weight axis of a variable font, so each weight is its
  own font and the host maps them to the families `gander-medium`, `gander-semibold` and
  `gander-mono-medium` (see `ui/theme.rs`).
- The fonts are unmodified upstream files. To update one, replace the file, change the version and
  hash here, and re-run `cargo test -p gander-host --lib ui::theme` and `cargo xtask notices`.
- Check a file: `sha256sum host/gander-host/assets/fonts/*` and compare with the table.
