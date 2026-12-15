//! The user's own MCP servers (lot A-43, ADR 0070): a server of `mcp.json`, here the test
//! server started as the user's, is third-party (every tool destructive, every call asked),
//! its tools named after it, a tool switched off never offered nor called; `--mcp-check` starts
//! a server of the file and says its tools, or why not.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::path::{Path, PathBuf};
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};

    use serde_json::{Value, json};
    use sherlockd::broker::{Broker, Consent, Decision, Journal, Request};
    use sherlockd::mcp::{Level, McpClient, McpError, McpServers, ServerConfig, ToolHost};

    const EXE: &str = env!("CARGO_BIN_EXE_sherlockd");

    struct Answers(Decision, Arc<Mutex<Vec<Request>>>);

    impl Consent for Answers {
        fn ask<'a>(
            &'a mut self,
            request: &'a Request,
        ) -> Pin<Box<dyn Future<Output = Decision> + Send + 'a>> {
            self.1.lock().unwrap().push(request.clone());
            let decision = self.0;
            Box::pin(async move { decision })
        }
    }

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sherlockd-user-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The user's file, with the test server as `notes`, its `vider_corbeille` switched off.
    fn file() -> sherlock_mcp::Config {
        let text = json!({ "mcpServers": {
            "notes": {
                "command": EXE,
                "args": ["--test-server"],
                "env": { "NOTES_TOKEN": "secret" },
                "disabledTools": ["vider_corbeille"],
            },
            "off": { "command": EXE, "args": ["--test-server"], "disabled": true },
            "absent": { "command": "/nonexistent/server" },
        }});
        sherlock_mcp::Config::parse(&text.to_string()).unwrap()
    }

    #[tokio::test]
    async fn a_server_of_the_user_is_third_party_and_named_after_itself() {
        let dir = folder("served");
        let running = file().running();
        let names: Vec<_> = running.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            ["absent", "notes"],
            "the one switched off is not started"
        );
        let notes = running.iter().find(|s| s.name == "notes").unwrap();
        let mut config = ServerConfig::of_user(notes).unwrap();
        config.log = Some(dir.join("mcp/notes.log"));
        assert_eq!(
            config.env,
            [("NOTES_TOKEN".to_owned(), "secret".to_owned())]
        );
        let journal = Journal::open(&dir.join("journal.jsonl")).unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let consent = Box::new(Answers(Decision::Granted, asked.clone()));
        let mut servers = McpServers::with_broker(Broker::new(consent, journal));
        servers
            .add(McpClient::spawn(&config).await.unwrap())
            .await
            .unwrap();
        let tools: Vec<_> = servers
            .tools()
            .iter()
            .map(|t| (t.name.as_str(), t.level))
            .collect();
        // `echo` says it only reads: a server of the user is not believed.
        assert_eq!(tools, [("notes__echo", Level::Destructive)]);
        let output = servers
            .call("notes__echo", json!({ "texte": "bonjour" }))
            .await
            .unwrap();
        assert_eq!(output.text, "bonjour", "called by its own name");
        let asked: Vec<_> = asked
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.tool.clone())
            .collect();
        assert_eq!(
            asked,
            ["notes__echo"],
            "asked, under the name the user sees"
        );
        // Switched off: neither offered nor callable, whatever the name tried.
        for name in ["notes__vider_corbeille", "vider_corbeille", "echo"] {
            assert!(matches!(
                servers.call(name, json!({})).await,
                Err(McpError::UnknownTool(_))
            ));
        }
        servers.shutdown().await;
        assert!(dir.join("mcp/notes.log").exists(), "its error output kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `sherlockd --mcp-check <name>` with the user's file in `config`.
    fn check(config: &Path, state: &Path, name: &str) -> Value {
        let output = std::process::Command::new(EXE)
            .args(["--mcp-check", name])
            .env("XDG_CONFIG_HOME", config)
            .env("XDG_STATE_HOME", state)
            .output()
            .unwrap();
        assert!(output.status.success());
        serde_json::from_slice(&output.stdout).unwrap()
    }

    #[test]
    fn the_check_says_a_server_s_tools_or_why_not() {
        let dir = folder("check");
        let (config, state) = (dir.join("config"), dir.join("state"));
        file().write(&config.join(sherlock_mcp::FILE)).unwrap();
        // Every tool, those switched off included, by the server's own names; switched off
        // servers are checked too.
        for name in ["notes", "off"] {
            let answer = check(&config, &state, name);
            assert_eq!(answer["ok"], true, "{answer}");
            let tools: Vec<_> = answer["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["name"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(tools, ["echo", "vider_corbeille"]);
        }
        assert!(state.join("sherlock/mcp/notes.log").exists());
        for name in ["absent", "nobody"] {
            let answer = check(&config, &state, name);
            assert_eq!(answer["ok"], false);
            assert!(!answer["error"].as_str().unwrap().is_empty());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
