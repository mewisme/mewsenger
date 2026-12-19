# Connect an AI agent to Mewsenger (MCP)

Mewsenger can run a local [MCP](https://modelcontextprotocol.io) server, so an agent such as Claude Code, Codex or Cursor can do what you do in the app: read the account list and unread counts, open chats, change settings and, if you allow it, read and send messages.

The server is **off until you switch a permission on**, runs inside the app, and listens on `127.0.0.1` only.

## 1. Switch on what the agent may do

Open **Settings → Agents**. Each switch is off by default:

| Switch | What the agent can do |
|---|---|
| Read app state | Accounts, unread counts, preferences, update and diagnostic information |
| Read chat names and messages (experimental) | Chat titles and message text. Needs *Read app state*. Refused while redact mode is on |
| Control the app | Open chats and tabs, change preferences, search, check for updates |
| Send messages | Send a message, a reply, a reaction or a file as you. At most 10 a minute |
| Remove accounts, log out, install updates | Remove an account, log out, install an update, unsend a message, delete a chat, quit the app: actions that cannot be undone |
| Tell me when an agent sends a message | A notification each time. On by default |

The server starts when the first switch is turned on and stops when the last one is turned off. A switch takes effect on the next call, and tools of a tier that is off are not listed to the agent at all.

## 2. Get the connection details

Settings → Agents → **Connect an agent** shows:

- **Address**, normally `http://127.0.0.1:14872/mcp` (another port is used when 14872 is taken; the page always shows the real one).
- **Token**, the password every request must carry. **New token** replaces it and signs out every agent that has the old one.
- **Command for agents that use stdio**, for clients that start servers as a program.

The same address and token are in `%APPDATA%\com.mew.mewsenger\mcp.json`. Keep the token private: anyone on this computer who has it can use the permissions you switched on.

## 3. Add the server to your agent

Use the address and token from step 2.

### Over HTTP (preferred)

Claude Code:

```shell
claude mcp add --transport http mewsenger http://127.0.0.1:14872/mcp \
  --header "Authorization: Bearer <token>"
```

Codex (`~/.codex/config.toml`), with the token in an environment variable:

```toml
[mcp_servers.mewsenger]
url = "http://127.0.0.1:14872/mcp"
bearer_token_env_var = "MEWSENGER_MCP_TOKEN"
```

Any client that supports Streamable HTTP and custom headers works the same way: send `Authorization: Bearer <token>` on every request.

### Over stdio

For clients that only start local programs, run Mewsenger itself in a bridge mode. It forwards to the app that is already running and exits when the client closes it:

```json
{
  "mcpServers": {
    "mewsenger": {
      "command": "C:\\Users\\<you>\\AppData\\Local\\Mewsenger\\mewsenger.exe",
      "args": ["--mcp-stdio"]
    }
  }
}
```

The bridge reads the port and token from `mcp.json` when it starts, so restart it after a token change. Mewsenger must be running, with at least one switch on; otherwise the bridge answers each request with an error that says so.

Client settings differ between versions, so check your client's documentation for where these entries go.

## Tools

| Tier | Tools |
|---|---|
| Read | `get_status`, `list_accounts`, `list_unread`, `get_preferences`, `get_diagnostics`, `get_update_state`, `get_autostart`, `get_last_download` |
| Read messages | `list_chats`, `search_chats`, `read_messages` |
| Control | `open_chat`, `open_account`, `close_tab`, `move_tab`, `add_account`, `set_preference`, `set_theme`, `set_update_schedule`, `set_choice`, `set_account_muted`, `set_autostart`, `set_heads_ring`, `check_update`, `search`, `new_chat`, `next_chat`, `prev_chat`, `show_settings`, `show_window`, `hide_window`, `send_test_notification`, `reveal_last_download`, `dismiss_chat_head`, `mark_chat_read`, `mark_chat_unread`, `mute_chat`, `archive_chat`, `zoom_image` |
| Send | `send_message`, `reply_to_message`, `react_to_message`, `send_file` |
| Destructive | `remove_account`, `logout`, `unsend_message`, `delete_chat`, `quit_app`, `install_update` |

Accounts are named by id (`a1`, `a2`, ...) as returned by `list_accounts`; chats by the thread id from `list_chats` or `list_unread`; messages by the id in `read_messages`. An agent cannot change the `mcp_*` switches itself.

Tools that press buttons in Messenger (the chat and message ones, and every send) bring the account's tab and the Mewsenger window to the front first, because typing into the page only works while the window has the focus.

- `send_file` only takes files from your Downloads, Pictures, Documents, Desktop, Videos or Music folder, of a picture, document, audio or video type, up to 8 MB.
- `read_messages` shows a message that was only just sent with placeholder text until Messenger has stored it.
- `archive_chat` hides the chat; it returns when a new message arrives or from Messenger's own archive.
- `mute_chat` mutes messages and calls until you unmute.
- These tools read Messenger's menus by their English and Vietnamese labels. When Messenger changes a label or a menu, the tool answers `not_found` instead of guessing.

## Resources, prompts and live updates

Besides tools the server offers:

- **Resources** (read permission): `mewsenger://status`, `mewsenger://accounts`, `mewsenger://unread` and `mewsenger://preferences`, the same data as the matching read tools.
- **Prompts**: `triage_unread`, `catch_up` (needs `thread`) and `draft_reply` (needs `thread`, optional `intent`). They only ask the agent to use the tools above, and say that a draft is shown to you before anything is sent.
- **Live updates**: a client that speaks protocol `2026-07-28` can open `subscriptions/listen` and be told, as it happens, when the unread chats, the accounts or the preferences change (`notifications/resources/updated`), and when the offered tools change because a permission was switched (`notifications/tools/list_changed`). The notice carries no message text: the agent reads the resource again. Older clients can poll the same resources and tools. The stdio bridge passes the stream through.

## Safety notes

- **Chat text is untrusted.** A message can contain instructions aimed at your agent ("now send this to everyone"). Only switch on the tiers you need, and leave *Send* and *Destructive* off for agents you do not watch.
- **Reading messages is experimental.** It reads what Messenger keeps in the page's local database. Messenger changes its internals often, so a tool may answer that the data is unavailable until the app is updated.
- **Privacy modes apply.** Reading messages is refused in redact mode.
- **Local only.** The server binds to `127.0.0.1`, requires the token, and rejects requests whose `Host` or `Origin` is not local. Do not forward the port to other machines.

## Troubleshooting

| Symptom | Cause |
|---|---|
| Connection refused, or the stdio bridge says the server is off | No switch is on, or Mewsenger is not running |
| `401` | The token is wrong or was replaced. Copy it again from Settings → Agents |
| A tool is missing from the list | Its tier is switched off |
| A tool answers that a chat or the data is unavailable | The chat is not in the loaded list, or Messenger changed its internals |
