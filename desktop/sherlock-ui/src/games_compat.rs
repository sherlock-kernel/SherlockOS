//! The texts of « Rendre compatible » (lot J-30, `docs/games.md`): a sentence for each cause and
//! verdict, a label for each fix, by the keys of `games::compat` (`Kind::key`, `Fix::key`,
//! `Verdict::key`), so that the Games interface and Sherlock name them alike
//! (`locales/<lang>/games-compat.ftl`).

use crate::i18n::Tr;

/// The sentence of a cause, by its key.
pub fn cause(key: &str) -> Option<Tr> {
    Some(match key {
        "no-log" => Tr("games-compat-cause-no-log"),
        "vc-runtime" => Tr("games-compat-cause-vc-runtime"),
        "dotnet" => Tr("games-compat-cause-dotnet"),
        "d3dcompiler" => Tr("games-compat-cause-d3dcompiler"),
        "dxvk" => Tr("games-compat-cause-dxvk"),
        "vkd3d" => Tr("games-compat-cause-vkd3d"),
        "vulkan-loader" => Tr("games-compat-cause-vulkan-loader"),
        "wrong-gpu" => Tr("games-compat-cause-wrong-gpu"),
        "anticheat-runtime" => Tr("games-compat-cause-anticheat-runtime"),
        "anticheat-blocked" => Tr("games-compat-cause-anticheat-blocked"),
        "broken-prefix" => Tr("games-compat-cause-broken-prefix"),
        "documents-link" => Tr("games-compat-cause-documents-link"),
        "shader-cache" => Tr("games-compat-cause-shader-cache"),
        "crash" => Tr("games-compat-cause-crash"),
        _ => return None,
    })
}

/// The label of a fix, by its key.
pub fn fix(key: &str) -> Option<Tr> {
    Some(match key {
        "tool" => Tr("games-compat-fix-tool"),
        "runtime" => Tr("games-compat-fix-runtime"),
        "options-wined3d" => Tr("games-compat-fix-options-wined3d"),
        "options-no-sync" => Tr("games-compat-fix-options-no-sync"),
        "options-dx11" => Tr("games-compat-fix-options-dx11"),
        "options-offload" => Tr("games-compat-fix-options-offload"),
        "options-log" => Tr("games-compat-fix-options-log"),
        "options-restore" => Tr("games-compat-fix-options-restore"),
        "redist-vcrun2022" => Tr("games-compat-fix-redist-vcrun2022"),
        "redist-dotnet48" => Tr("games-compat-fix-redist-dotnet48"),
        "redist-d3dcompiler-47" => Tr("games-compat-fix-redist-d3dcompiler-47"),
        "shader-cache" => Tr("games-compat-fix-shader-cache"),
        "prefix" => Tr("games-compat-fix-prefix"),
        "documents" => Tr("games-compat-fix-documents"),
        _ => return None,
    })
}

/// The sentence of a verdict, by its key.
pub fn verdict(key: &str) -> Option<Tr> {
    Some(match key {
        "fixable" => Tr("games-compat-verdict-fixable"),
        "outside" => Tr("games-compat-verdict-outside"),
        "no-fix" => Tr("games-compat-verdict-no-fix"),
        "blocked" => Tr("games-compat-verdict-blocked"),
        "no-journal" => Tr("games-compat-verdict-no-journal"),
        "unknown" => Tr("games-compat-verdict-unknown"),
        _ => return None,
    })
}

/// The words of Sherlock's sheet in the Games interface (lot J-51).
pub mod text {
    use crate::i18n::Tr;

    pub const UNDOABLE: Tr = Tr("games-compat-undoable");
    pub const KEPT_ASIDE: Tr = Tr("games-compat-kept-aside");
    pub const FINAL: Tr = Tr("games-compat-final");
    pub const RUNNING: Tr = Tr("games-compat-running");
    pub const UNDOING: Tr = Tr("games-compat-undoing");
    pub const DONE: Tr = Tr("games-compat-done");
    pub const FAILED: Tr = Tr("games-compat-failed");
    pub const FAILED_PARTLY: Tr = Tr("games-compat-failed-partly");
    pub const UNDO: Tr = Tr("games-compat-undo");
    pub const UNDONE: Tr = Tr("games-compat-undone");
    pub const UNDO_FAILED: Tr = Tr("games-compat-undo-failed");
    pub const APPLY: Tr = Tr("games-compat-apply");
    pub const JOURNAL: Tr = Tr("games-compat-journal");
    pub const JOURNAL_EMPTY: Tr = Tr("games-compat-journal-empty");
}
