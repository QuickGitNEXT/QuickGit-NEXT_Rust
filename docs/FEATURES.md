# QuickGitRust feature map vs QuickGit-NEXT

| QuickGit-NEXT area | QuickGitRust status |
|--------------------|---------------------|
| Open / discover repo | CLI + lib |
| Status / changes | CLI + lib |
| Stage / commit | CLI + lib |
| Branches create/checkout | CLI + lib |
| Log / history | CLI + lib |
| Diff | CLI + lib |
| Remotes / fetch | CLI + lib |
| Tags | CLI + lib |
| Stash list/push | CLI + lib |
| Clone / init | CLI + lib |
| Recent repos prefs | CLI + lib |
| UI modes (Material / Classic A11 / Chrome) | Prefs only |
| Themes / NamedPalettes | Planned (GUI) |
| PR / Issues / Actions | Planned (API clients) |
| LFS | Planned |
| Desktop Compose UI | Planned (iced/egui) |
| Android | Out of scope for this binary |

The library crate is structured so a future GUI can call the same services.
