# ADR 0070: the user's own MCP servers: third-party, from a file in Claude Desktop's shape

- Status: accepted
- Date: 2026-12-15
- Lot: A-43 (the page that manages them: A-44)

## Context

Sherlock's tools are his own MCP servers, written in `sherlockd` (`servers()` in
`src/main.rs`): windows, files, containers, packages, services, settings, games… The user
cannot add one. Every MCP client people use lets them: Claude Desktop reads
`claude_desktop_config.json` (`{"mcpServers": {"name": {"command", "args", "env"}}}`), and
Cursor, VS Code and Zed read the same shape; every MCP server's documentation gives its entry in
it. The audit of lot A-41 (`docs/design/launcher-sherlock-audit.md`) ranks this third: a GitHub,
a database or a notes server is out of Sherlock's reach, and nothing shows which tools he has.

What attacks it: a server is a program of the user's choosing, run with the user's rights; its
tool descriptions go to the model (tool poisoning); its annotations may lie (`readOnlyHint` on a
tool that deletes); its tool names may take ours (`vider_corbeille`); it may hang, crash, or
print without end; its file holds keys (`env`).

## Decision

**A file in Claude Desktop's shape.** `$XDG_CONFIG_HOME/sherlock/mcp.json`, `mcpServers` with
`command`, `args` and `env` as Claude Desktop writes them, so that a server's documented entry
is pasted as it is, and Claude Desktop's file is imported by copying its entries. Two keys of
our own, as Cursor names them: `disabled` (the server kept, not started) and `disabledTools`
(tools never offered to the model). An entry with `url` (a remote server) was kept and shown, not
started; ADR 0075 (lot A-57) speaks to it over HTTP, its token in the keyring. The crate
`sherlock-mcp` reads and writes it, for `sherlockd` and for Control Room (lot A-44); a write
keeps what the file holds besides, and makes it 0600 in a 0700 folder, written whole then
renamed.

**Third-party, always.** A server of the file is `Trust::ThirdParty`: its annotations are
ignored and every tool is destructive, so every call goes through the consent broker and its
window, held (ADR 0015, ADR 0031), and is journaled. A plan proposed once still covers its
steps (ADR 0031 as amended by A-21). Nothing in the file can make a server « ours ». Whether a
user may let a tool of theirs run unasked is left for later: not before the journal shows what
it did, and never for a tool that reaches outside the machine.

**Named after their server.** The model sees `<server>__<tool>` (`github__create_issue`), and
the server is called by its own name: a server never takes the name of one of ours nor of
another server's tool, and the consent window and the journal say which server acts. A name
that does not fit (64 characters with Claude Code's `mcp__sherlock__`, letters, digits, `-` and
`_`) leaves its tool out. A server never takes the name of one of Sherlock's own servers.

**Started as ours are, with their keys only.** Each server starts with each request of
Sherlock, as his own do: the environment emptied (`mcp::ENV_ALLOWED`), then the entry's `env`;
tied to `sherlockd`'s life; each request bounded in time (60 s, `npx` may download first);
descriptions cut and schemas bounded as for any server. Its error output goes to
`$XDG_STATE_HOME/sherlock/mcp/<name>.log` (0600, started again past 256 KiB), which Control
Room shows. A server that does not start, or whose list is refused, is left with a warning:
Sherlock answers with the others. 32 servers at most.

**A check.** `sherlockd --mcp-check <name>` starts a server of the file, switched on or not,
asks its tools (those switched off included) and prints one JSON line: what Control Room's page
shows to list its tools and switch them.

## Consequences

- The user's servers run their own code with the user's rights, as in every MCP client: adding
  one is trusting its program. What the consent broker guarantees is that none of its tools runs
  without the user's « oui » on the exact call.
- Each request starts every server switched on: a slow server slows every answer. The page
  shows how long a check took.
- Remote servers (`url`, Streamable HTTP): ADR 0075. Per-tool « Toujours autoriser » is for
  later.
