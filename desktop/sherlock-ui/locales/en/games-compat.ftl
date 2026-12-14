# « Rendre compatible » (lot J-30): why a game fails under Proton, and the fixes Sherlock offers.

games-compat-cause-no-log = There is no Proton log. The cause of the failure is not known.
games-compat-cause-vc-runtime = Microsoft's Visual C++ libraries are missing.
games-compat-cause-dotnet = .NET Framework is missing.
games-compat-cause-d3dcompiler = A DirectX graphics component (d3dcompiler_47) is missing.
games-compat-cause-dxvk = The graphics translation layer (DXVK) cannot use the graphics card.
games-compat-cause-vkd3d = The DirectX 12 translation layer (VKD3D) fails.
games-compat-cause-vulkan-loader = Vulkan is not installed on the system.
games-compat-cause-wrong-gpu = The game uses the integrated graphics chip instead of the dedicated graphics card.
games-compat-cause-anticheat-runtime = The game's anti-cheat needs a Steam module that is not installed.
games-compat-cause-anticheat-blocked = This game's anti-cheat does not accept Linux. Getting around it would put your account at risk.
games-compat-cause-broken-prefix = The game's Windows folder (its Proton prefix) is damaged.
games-compat-cause-documents-link = The game's Documents are not linked to your Documents folder.
games-compat-cause-shader-cache = The game's graphics cache is very large or damaged.
games-compat-cause-crash = The game stops unexpectedly.

games-compat-fix-tool = Try another version of Proton
games-compat-fix-runtime = Install Steam's anti-cheat module
games-compat-fix-options-wined3d = Switch graphics layer (WineD3D)
games-compat-fix-options-no-sync = Turn off optimized synchronization
games-compat-fix-options-dx11 = Start the game in DirectX 11
games-compat-fix-options-offload = Start the game on the dedicated graphics card
games-compat-fix-options-log = Write the Proton log at the next start
games-compat-fix-options-restore = Restore the previous launch options
games-compat-fix-redist-vcrun2022 = Install Visual C++ in the game's Windows folder
games-compat-fix-redist-dotnet48 = Install .NET Framework 4.8 in the game's Windows folder
games-compat-fix-redist-d3dcompiler-47 = Install d3dcompiler_47 in the game's Windows folder
games-compat-fix-shader-cache = Put the graphics cache aside
games-compat-fix-prefix = Make the game's Windows folder again
games-compat-fix-documents = Link the game's Documents to your Documents folder

games-compat-verdict-fixable = A fix may be enough. Nothing changes before you agree.
games-compat-verdict-outside = The problem comes from the system, not the game.
games-compat-verdict-blocked = This game uses an anti-cheat that refuses Linux. No fix can start it.
games-compat-verdict-unknown = Sherlock found nothing unusual in the log.
games-compat-verdict-no-fix = No fix can be made on this computer.
games-compat-verdict-no-journal = No log for this game. Start it once, then ask again.

# Sherlock's sheet in the Games interface (lot J-51).
games-compat-reading = Sherlock reads the log of { $game }…
games-compat-read = Sherlock read the log of { $game }
games-compat-last-launch = { $seconds ->
    [one] Last launch: { $when } at { $time }, stopped after { $seconds } second.
   *[other] Last launch: { $when } at { $time }, stopped after { $seconds } seconds.
}
games-compat-undoable = Can be undone
games-compat-kept-aside = The old one is kept
games-compat-final = Cannot be undone
games-compat-running = Under way…
games-compat-undoing = Undoing…
games-compat-done = Fix finished. Start the game again to check.
games-compat-failed = The fix failed. Nothing was changed.
games-compat-failed-partly = The fix failed. Part of the game's Windows folder may have been changed.
games-compat-undo = Undo the fix
games-compat-undone = Fix undone. The game is back to its setting from before.
games-compat-undo-failed = The fix cannot be undone. The game keeps the fix's setting.
games-compat-apply = Apply
games-compat-journal = See the log
games-compat-journal-empty = The log is empty.
