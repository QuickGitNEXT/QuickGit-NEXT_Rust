# QuickGitRust feature map vs QuickGit-NEXT

| QuickGit-NEXT area | QuickGitRust status |
|--------------------|---------------------|
| Open / discover repo | CLI + GUI |
| Status / changes | CLI + GUI |
| Stage / commit | CLI + GUI |
| Branches create/checkout | CLI + GUI |
| Log / history | CLI + GUI |
| Diff | CLI + GUI |
| Remotes / fetch | CLI + GUI |
| Tags | CLI + GUI |
| Stash list/push | CLI + GUI |
| Clone / init | CLI + GUI |
| Recent repos prefs | CLI + GUI |
| GitHub credentials (PAT) | GUI |
| Browse personal / org repos | GUI |
| Clone from GitHub browse | GUI |
| UI modes (Material / Classic A11 / Chrome) | Prefs only |
| Themes / NamedPalettes | Planned (GUI) |
| PR / Issues / Actions | Planned (API clients) |
| LFS | Planned |
| Desktop Compose UI | Planned (iced/egui) |
| Android | Out of scope for this binary |

The library crate is structured so a future GUI can call the same services.
