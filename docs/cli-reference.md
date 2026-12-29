\# CLI Exit Status and Output Streams



This reference covers the current `check`, `run`, and `diagnostics` commands as implemented in `src/main.rs`.



\## Exit Status



ViLok returns `ExitCode::SUCCESS` (`0`) when a command succeeds and `ExitCode::FAILURE` (non-zero, typically `1`) when it fails.



| Command | Exit `0` (success) | Non-zero exit (failure) |

| --- | --- | --- |

| `vilok check <file.vilok>` | The program passes checking. | Wrong arguments, file-read error (missing file, non-`.vilok` extension, invalid UTF-8, file too large, or I/O error), or a check error. |

| `vilok run <file.vilok>` | The program passes checking and finishes running. | Wrong arguments, file-read error, a check error (before any step runs), or a runtime error. |

| `vilok diagnostics <file.vilok>` | File is read and checked—even if the check reports errors (`"passed":false`). | Wrong arguments or a file-read error. |



\## Output Streams (`stdout` vs. `stderr`)



| Command | `stdout` | `stderr` |

| --- | --- | --- |

| `vilok check <file.vilok>` | `Check passed. No steps ran.` | Usage, file-read, or check error message. |

| `vilok run <file.vilok>` | Normal program output from `show` and prompts. | Usage, file-read, check, or runtime error message. |

| `vilok diagnostics <file.vilok>` | Single-line JSON: `{"diagnostics":\[],"passed":true}` when valid, or `{"diagnostics":\[{"line":<n>,"message":"...","source":"..."}],"passed":false}` when the check fails. | Usage or file-read error message only. |



Because `diagnostics` exits `0` when reporting checker errors in JSON, scripts and editors should inspect the `"passed"` field in `stdout` rather than relying on the exit code alone.



\## What to Do After a Failed `check`



1\. Read the error message printed to `stderr`.

2\. If it mentions arguments or the file path, make sure the file exists, ends in `.vilok`, and is saved as UTF-8 text.

3\. If it reports a program error, go to the reported `Line <n>` in your `.vilok` file and fix that line first—`check` stops before running any steps (`No steps ran.`).

4\. Re-run `cargo run -- check <file.vilok>` until it prints `Check passed. No steps ran.` and exits `0`.

5\. If an error message is still unclear, see \[troubleshooting](troubleshooting.md).

