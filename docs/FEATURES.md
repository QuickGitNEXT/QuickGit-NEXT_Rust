# QuickGitRust feature map vs QuickGit-NEXT

| QuickGit-NEXT area | QuickGitRust status |
|--------------------|---------------------|
| Open / discover repo | CLI + GUI |
| Status / changes | CLI + GUI |
| Stage / commit | CLI + GUI |
| Branches create/checkout | CLI + GUI |
| Log / history | CLI + GUI |
| Diff (workdir) | CLI + GUI |
| Diff (selected commit) | GUI |
| Revert commit | GUI |
| Cherry-pick commit | GUI |
| Remotes / fetch / pull / push | CLI + GUI |
| Add remote (fork) + pull from fork | GUI |
| Tags | CLI + GUI |
| Stash list/push | CLI + GUI |
| Clone / init | CLI + GUI |
| Recent repos prefs | CLI + GUI |
| Multi-tab open repos | GUI |
| File manager + in-app editor | GUI |
| Wiki pages | GUI |
| GitHub credentials (PAT) | GUI |
| Browse personal / org repos | GUI |
| Clone from GitHub browse | GUI |
| Profile (repos / followers) | GUI |
| Issues (list / create / comment) | GUI |
| Pull requests (list / create) | GUI |
| Actions (list / dispatch / watch) | GUI |
| Cancel / restart workflow runs | GUI |
| Releases (list / create / download) | GUI |
| Git LFS | GUI |
| UI modes (Material / Classic A11 / Chrome) | Prefs only |
| Themes / NamedPalettes | Planned (GUI) |
| Desktop Compose UI | Planned (iced/egui) |
| Android | Out of scope for this binary |

The library crate is structured so a future GUI can call the same services.
