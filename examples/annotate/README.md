# Manual Annotate destinations on Linux

This prototype replaces the recent OpenCode sessions in **Send to…** for one Hex process.
It leaves OpenCode available to the rest of Hex. Without `HEX_ANNOTATE_DESTINATION`,
Annotate uses the normal router.

Build Hex from this branch. The example adapter uses Python 3.14,
`mcp==2.3.0` and `aiohttp`. From the checkout, launch a separate test instance.

```sh
export HEX_APPLICATION_SUPPORT_DIR="$PWD/target/annotate-profile"
export HEX_POC_LAUNCH="$PWD/target/debug/hex"
python examples/annotate/t3.py
```

Complete setup in the test profile. From a second terminal in the checkout, run
the following command once to start and once to finish recording.

```sh
HEX_APPLICATION_SUPPORT_DIR="$PWD/target/annotate-profile" target/debug/hex annotate toggle
```

Pick **Send to… → Dry run / Local preview**. The adapter prints byte counts and
does not contact T3. This profile has its own service socket, models and recordings.
The usual system shortcut still controls the installed instance.

Quit the test app before restarting with `python examples/annotate/t3.py --live`.
Open the local authorization URL printed by the adapter and approve access in T3.
The adapter holds its OAuth credentials in memory. The picker lists up to 1,000
recent threads and filters out subagents, read-only threads and pending questions.
**Selecting a live row immediately sends the summary and image to that thread.**
There is no undo, automatic retry or saved rule. Check the thread before retrying
an unconfirmed send. Revoke the client in T3 when finished testing.

## Adapter protocol

Set `HEX_ANNOTATE_DESTINATION` to an owner-only JSON file containing a loopback
port, token (at least 32 characters) and instance identifier (32 hex digits).
Both requests use bearer authorization on IPv4 loopback, without redirects or a proxy.

- `GET /targets` returns rows with `id`, `title`, optional `directory` and
  `updatedMs`. A single fixed destination can return a one-element array.
- `POST /capture` receives `target`, Markdown `text` and `files`. Each file contains
  a data URI, name, MIME type and description. A 2xx response confirms acceptance.

Run `python -m unittest discover -s examples/annotate` for adapter checks.
For the Rust delivery test, start the adapter with neither launch nor live enabled,
export the printed registration path in another terminal, then run
`scripts/check --run-ignored only local_destination_manual_pick`.
