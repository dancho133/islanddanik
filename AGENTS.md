# IslandDanik Agent Notes

Read [LESSONS.md](LESSONS.md) before starting work.

- Do not claim an app launched via `danikuse pc launch` stays running after `run_command` exits; the Windows shell Job Object terminates child processes on command exit.
- On visual or theme requests (colors, fonts, seasonal effects, icons), present concrete options or run a quick design alignment before changing default appearance tokens.
- Run `git fetch origin` and check `HEAD..origin/main` before inspecting code or reporting repository state.
- Do not rely on SetupAPI `DIGCF_PRESENT` alone for Bluetooth device presence; verify active connection (`BluetoothFindFirstDevice` `fConnected` / `DEVPKEY_Device_IsConnected`) and newest battery `FILETIME`.
