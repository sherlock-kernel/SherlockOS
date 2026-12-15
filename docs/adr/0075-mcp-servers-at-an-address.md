# ADR 0075: the user's MCP servers at an address: HTTP in sherlockd, the token in the keyring

- Status: accepted
- Date: 2026-12-15
- Lot: A-57 (amends ADR 0070)

## Context

ADR 0070 let the user add their own MCP servers, but only programs on standard input and
output. An entry with `url` was kept and shown, not started. More and more servers are only at
an address (Notion, Linear, Sentry, a company's own), and Claude Desktop, Claude Code and Cursor
speak to them over HTTP. The workspace had no HTTP client and no TLS.

There were two ways to reach them:

- bridge them through `mcp-remote`, an npm program that turns an address into standard input
  and output;
- speak HTTP in `sherlockd`.

The bridge needs Node in the base system and one more process per server. Its own login flow
would sit between the server and the consent broker.

## Decision

**sherlockd speaks HTTP itself** (`sherlockd/src/remote.rs`). The client is reqwest 0.13 with
none of its default features, over rustls 0.23. A server at an address is an `McpClient` like a
program's: the same requests, the same bounds (`MAX_MESSAGE_BYTES` for each message, and for
each line of an event stream), the same timeouts. It is `Trust::ThirdParty`, so every call goes
through the consent broker and its window, as for every server of the user (ADR 0015, ADR 0031).

**Streamable HTTP, then HTTP with SSE.** Each message is POSTed to the address, as MCP
2025-06-18 describes. The answer is JSON, or an event stream read event by event (a server's
`ping` is answered while it streams). The session the server gives (`Mcp-Session-Id`) goes with
every message after and is closed by a `DELETE`. A server that refuses the POST of `initialize`
with 400, 404 or 405 is an older one (MCP 2024-11-05): the address is opened by a GET, the
first event `endpoint` names where to POST, and that endpoint must be on the same origin.

**Only to the address given.**

- The address must be `https://`, or `http://` to this computer (`localhost`, `127.0.0.0/8`,
  `::1`). A server elsewhere is never spoken to in clear.
- No user and password in the address.
- No redirect is followed, so the token never goes anywhere but the address the user gave.

**TLS: rustls on aws-lc-rs, the system's roots.**

- aws-lc-rs, with the post-quantum key exchange first (X25519MLKEM768, rustls's
  `prefer-post-quantum`): what is recorded on the way today stays unreadable once quantum
  computers break X25519. Not `ring`: rustls deprecated its provider in 0.23.48 for lacking it.
  The cost is a larger C library in the build (AWS-LC, built by `cc`, without CMake).
- The roots are the system's store (`/etc/ssl/certs` on Linux), read by
  <!-- check-language: allow-next-line: the crate's own name -->
  `rustls-platform-verifier`, not those of `webpki-roots`. The system's store is the one
  `ca-certificates` updates with pacman. It also holds the roots an owner adds for a company's
  server or a home lab. With `webpki-roots`, Mozilla's list would be frozen into the binary
  until the next build, and a root that is removed would stay trusted until then.
- That crate is the one reqwest itself checks certificates with, at the same version, so there
  is one check.

**The token in the keyring, never in a file.**

- A server that needs one gets `Authorization: Bearer <token>`.
- The token is kept in the Secret Service keyring under the schema `org.sherlockos.McpServer`,
  attribute `server` (`sherlock_mcp::token`), as the saved hosts' passwords are (T-04).
- Control Room's « Serveurs MCP » form takes it once, beside the address, and forgets it when
  the server is removed.
- `mcp.json` never holds it. Its `headers` key, which some clients write, is not read.
- sherlockd reads the token when it connects, sends it to that address only, marks it sensitive
  in reqwest, and never writes it in a log (`mcp::Token`'s `Debug`).
- Without a keyring, or with a locked one, the server is spoken to without a token, and its
  401 says so.

**No OAuth yet.** MCP's authorization needs all of this:

- the protected resource's metadata;
- the authorization server's metadata;
- dynamic client registration;
- PKCE;
- a browser opened on a redirect to a local listener;
- tokens to refresh and keep.

That is a lot of security-sensitive code that is not needed to reach a server with a token,
which most servers also accept. It is left for its own lot, where it can be done cleanly.

## Consequences

- sherlockd now links an HTTP client and TLS (reqwest, hyper, rustls, aws-lc-rs). Only the user's
  servers at an address use them, and only when the user adds one.
- A server reached over HTTP is no more trusted than a program: its tools are third-party and
  every call asks.
- A token in the keyring is opened by the session: any program of the user can read it, as it
  can the hosts' passwords. It never sits in a file that is backed up or shared.
- OAuth, and importing the `headers` of another client's file into the keyring, are left for
  later.
