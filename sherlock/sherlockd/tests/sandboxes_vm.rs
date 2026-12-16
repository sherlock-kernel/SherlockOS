//! Lot L-35: Sherlock's sandboxes in a real microVM, where the machine has Podman, krun and KVM:
//! the CI's job `sandbox-vm` runs it in an Arch container (`.github/scripts/sandbox-vm.sh`), with
//! `SHERLOCKOS_SANDBOX_VM=1`. Elsewhere it says it is skipped and passes.
//!
//! What it proves: `creer_bac` makes a VM (its own kernel), sealed (no network); commands run in
//! `/bac`; the file tools write and read there and refuse a link; a folder given writable is
//! written but its `.git` is not, even by root unmounting it; the network given reaches out;
//! `jeter_bac` removes the VM.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use sherlockd::sandboxes_server::{Places, call_tool};

    /// A connection to a machine of the Internet by its address: no name to resolve.
    const TCP: &str = "timeout 10 bash -c 'exec 3<>/dev/tcp/1.1.1.1/80'";

    fn call(places: &Places, tool: &str, arguments: Value) -> String {
        call_tool(places, tool, &arguments).unwrap_or_else(|e| panic!("{tool}: {e}"))
    }

    /// The JSON line a command's report ends with.
    fn report(text: &str) -> Value {
        serde_json::from_str(text.lines().last().unwrap()).unwrap()
    }

    #[test]
    fn sherlock_s_sandbox_is_a_microvm_with_the_same_guarantees() {
        if std::env::var_os("SHERLOCKOS_SANDBOX_VM").is_none() {
            eprintln!("skipped: SHERLOCKOS_SANDBOX_VM is not set (no Podman and KVM asked for)");
            return;
        }
        let dir = std::env::temp_dir().join(format!("sherlock-vm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let site = home.join("code/site");
        std::fs::create_dir_all(site.join(".git/hooks")).unwrap();
        std::fs::write(site.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(site.join("README"), "bonjour du projet\n").unwrap();
        let places = Places::from_args(&["--home", home.to_str().unwrap()]).unwrap();

        let made = call(&places, "creer_bac", json!({}));
        eprintln!("{made}");
        assert!(made.contains("machine virtuelle à lui"), "{made}");
        assert!(!made.contains("bubblewrap"), "{made}");
        let listed = call(&places, "lister_bacs", json!({}));
        assert!(listed.contains("\"machine\":\"microVM\""), "{listed}");

        let ran = call(
            &places,
            "executer_dans_bac",
            json!({ "bac": "bac-1", "commande": "pwd; uname -r" }),
        );
        let said = report(&ran);
        assert_eq!(said["code"], 0, "{ran}");
        let host = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
        let out = said["sortie"].as_str().unwrap();
        assert!(out.starts_with("/bac\n"), "{out}");
        assert!(!out.contains(host.trim()), "its own kernel: {out}");
        let cut = call(
            &places,
            "executer_dans_bac",
            json!({ "bac": "bac-1", "commande": TCP, "delai": 20 }),
        );
        assert_ne!(report(&cut)["code"], 0, "no network: {cut}");

        // The file tools: /bac only, a link refused.
        call(
            &places,
            "ecrire_fichier_bac",
            json!({ "bac": "bac-1", "chemin": "notes.txt", "contenu": "écrit par Sherlock\n" }),
        );
        let read = call(
            &places,
            "lire_fichier_bac",
            json!({ "bac": "bac-1", "chemin": "notes.txt" }),
        );
        assert!(read.contains("écrit par Sherlock"), "{read}");
        call(
            &places,
            "executer_dans_bac",
            json!({ "bac": "bac-1", "commande": "ln -s /etc/shadow /bac/lien" }),
        );
        let refused = call_tool(
            &places,
            "lire_fichier_bac",
            &json!({ "bac": "bac-1", "chemin": "lien" }),
        );
        assert!(
            refused.as_ref().is_err_and(|e| e.contains("lien")),
            "{refused:?}"
        );
        let refused = call_tool(
            &places,
            "ecrire_fichier_bac",
            &json!({ "bac": "bac-1", "chemin": "lien", "contenu": "x" }),
        );
        assert!(refused.is_err(), "{refused:?}");

        // A folder given writable: written, its `.git` not, even by root unmounting it.
        let given = call(
            &places,
            "donner_dossier_bac",
            json!({ "bac": "bac-1", "projet": site.to_str().unwrap(), "ecriture": true }),
        );
        assert!(given.contains("modifiable"), "{given}");
        let ran = call(
            &places,
            "executer_dans_bac_ouvert",
            json!({ "bac": "bac-1", "commande":
                "cat /projet/README; echo du bac > /projet/nouveau.txt; cat /bac/notes.txt; \
                 umount /projet/.git; echo planted > /projet/.git/hooks/pre-commit; \
                 echo hacked > /projet/.git/HEAD; true" }),
        );
        let out = report(&ran)["sortie"].as_str().unwrap().to_owned();
        assert!(out.contains("bonjour du projet"), "{ran}");
        assert!(out.contains("écrit par Sherlock"), "its disk kept: {ran}");
        assert_eq!(
            std::fs::read_to_string(site.join("nouveau.txt")).unwrap(),
            "du bac\n"
        );
        assert_eq!(
            std::fs::read_to_string(site.join(".git/HEAD")).unwrap(),
            "ref: refs/heads/main\n",
            "{ran}"
        );
        assert!(!site.join(".git/hooks/pre-commit").exists(), "{ran}");
        let sealed = call_tool(
            &places,
            "executer_dans_bac",
            &json!({ "bac": "bac-1", "commande": "true" }),
        );
        assert!(sealed.is_err(), "an open sandbox's command is an action");

        // The network given: the machine's.
        call(&places, "donner_reseau_bac", json!({ "bac": "bac-1" }));
        let net = call(
            &places,
            "executer_dans_bac_ouvert",
            json!({ "bac": "bac-1", "commande": TCP, "delai": 30 }),
        );
        assert_eq!(report(&net)["code"], 0, "{net}");

        let thrown = call(&places, "jeter_bac", json!({ "bac": "bac-1" }));
        assert!(thrown.contains("jeté"));
        assert!(
            sandbox_engine::Engine::system()
                .get("sherlock-bac-1")
                .is_err(),
            "its VM is gone"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
