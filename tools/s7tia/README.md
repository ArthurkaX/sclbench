# s7tia

Read-only helper (`s7tia.exe`, .NET Framework 4.8, x64) that talks to an open Siemens TIA Portal via Openness reflection (no `Siemens.Engineering.dll` needed at build time).

Protocol: one JSON object per line on UTF-8 (no BOM) stdin/stdout, matching `tools/s7com/src/protocol.rs` (`{"id":N,"op":"..."}` -> `{"id":N,"ok":...}` or `{"id":N,"err":"..."}`, with `{"id":N,"progress":{...}}` during `export`).

## Requests
- `hello` -> `{protocol, version, pointer_bits, openness: [{version, path}], warnings: [...]}`
- `processes` -> `[{pid, project_path, mode}]` (`TiaPortal.GetProcesses()` only)
- `attach {pid}` -> `{pid, attached}` (refusal returns `err` `"permission refused: ..."`; with several TIA versions installed, attach in a new helper: `processes` loads the newest Openness, which stays loaded, and another version is then an `err`)
- `programs` -> `[{id, name, order_number, firmware, family}]`
- `blocks {program}` -> `[{name, kind, number, language, folder, consistent, know_how, modified, code_modified}]` (walks `Devices`, nested `DeviceGroups`, `UngroupedDevicesGroup`, and `TypeGroup`)
- `export {program, names, dir}` -> `[{name, kind, ok | error, know_how?}]` into an empty/new `dir` (`.scl`/`.db`/`.awl`/`.udt` via `GenerateSource`; `.xml` SimaticML via `Export(WithDefaults)` for LAD/FBD/GRAPH; know-how protected blocks are reported, not exported)
- `create {dir, name, device, files: [{name, path, needs?}]}` -> `{project_path, compile_state, errors, warnings, messages, blocks, error?}` (refuses when a project is open, `dir/name` exists, or a file is missing; creates project + device, deletes only the default `Main` OB, imports in up to 4 passes while progress is made with `needs` gating for instance DBs, compiles, saves, and leaves the project open)
- `quit` -> `"bye"` (EOF also exits cleanly)

## Read-only guarantee
All project-mutating calls (`Create`, `CreateFromFile`, `CreateWithItem`, `Delete`, `GenerateBlocksFromSource`, `Import`, `Compile`, `Save`, `SetAttribute` for OB `CyclicTime`/`PhaseOffset`/`PriorityNumber`, `Parameters.Find(name).Value` for technology object parameters, and `ActiveLanguages.Add`) live exclusively in `tools/s7tia/ProjectWriter.cs`. Every other `tools/s7tia/*.cs` file stays strictly read-only, and `Close`, `Online`, and `Download` are forbidden everywhere. Enforced by `tools/s7tia.Tests`.

## Build & test
```sh
tools/s7tia/build.sh                  # -> ~/Scratch/sclbench/s7tia-out/s7tia.exe
dotnet run --project tools/s7tia.Tests
```
