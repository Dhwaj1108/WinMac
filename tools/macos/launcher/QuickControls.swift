import SwiftUI
import AppKit

/// Live telemetry + one-click system/game optimization controller shared across
/// WinMac.app's main pages and the persistent macOS menu bar extra.
@MainActor
final class SystemControls: ObservableObject {
    @Published var cpuPercent: Double = 0
    @Published var ramFreeGb: Double = 0
    @Published var ramTotalGb: Double = Double(ProcessInfo.processInfo.physicalMemory) / 1_073_741_824.0
    @Published var ramFreePct: Int = 0
    @Published var swapUsedMb: Int = 0
    @Published var thermalText: String = "Nominal"
    @Published var thermalHot: Bool = false
    @Published var cpuSpeedLimit: Int = 100
    @Published var gameRunning: Bool = false
    @Published var gameFps: String = "--"
    @Published var gameCpu: String = "--"
    @Published var liveFpsCap: Int = 0
    @Published var gpuUsedMb: Int = 0
    @Published var gpuTargetMb: Int = 0
    @Published var streamUsedMb: Int = 0
    @Published var streamBudgetMb: Int = 0
    @Published var actionMessage: String = "Ready — click any control to optimize live."
    @Published var busy: Bool = false
    @Published var useMods: Bool = true
    @Published var scriptProfileExists: Bool = false

    var savesFolder: URL = SavesFolder.current()
    private var timer: Timer?
    private let worker = DispatchQueue(label: "winmac.system.controls", qos: .utility)

    private var titleDataDir: URL {
        savesFolder.appendingPathComponent("7952987A")
    }

    private var scriptUrl: URL {
        URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Games/launch_gtavi.sh")
    }

    private var profileEnvUrl: URL {
        URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Games/.gtavi_profile.env")
    }

    var hasLaunchScript: Bool {
        FileManager.default.isExecutableFile(atPath: scriptUrl.path)
    }

    func startMonitoring(savesFolder: URL) {
        self.savesFolder = savesFolder
        refresh()
        guard timer == nil else { return }
        timer = Timer.scheduledTimer(withTimeInterval: 2.0, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.refresh() }
        }
    }

    func refresh() {
        let saves = titleDataDir
        let profilePath = profileEnvUrl.path
        let thermalState = ProcessInfo.processInfo.thermalState
        worker.async {
            let mem = Self.readMemoryStats()
            let cpu = Self.readCpuPercent()
            let limit = Self.readThermalLimit()
            let proc = Self.readGameProcess()
            let fps = Self.readLatestLogFps()
            let live = Self.readLiveStatus(dir: saves)
            let profileExists = FileManager.default.fileExists(atPath: profilePath)

            let (thermLabel, isHot): (String, Bool) = {
                if limit < 90 || thermalState == .critical {
                    return ("Throttling (\(limit)%)", true)
                }
                switch thermalState {
                case .serious: return ("Hot (\(limit)%)", true)
                case .fair: return ("Warm (\(limit)%)", false)
                default: return ("Cool (\(limit)%)", false)
                }
            }()

            DispatchQueue.main.async {
                self.ramFreeGb = mem.freeGb
                self.ramFreePct = mem.freePct
                self.swapUsedMb = mem.swapMb
                self.cpuPercent = cpu
                self.cpuSpeedLimit = limit
                self.thermalText = thermLabel
                self.thermalHot = isHot
                self.gameRunning = proc.running
                self.gameCpu = proc.cpuText
                self.gameFps = live.fpsText ?? fps
                self.liveFpsCap = live.fpsCap
                self.gpuUsedMb = live.gpuUsedMb
                self.gpuTargetMb = live.gpuTargetMb
                self.streamUsedMb = live.streamUsedMb
                self.streamBudgetMb = live.streamBudgetMb
                self.scriptProfileExists = profileExists
            }
        }
    }

    func freeRam() {
        guard !busy else { return }
        busy = true
        actionMessage = "Cleaning idle apps and caches…"
        let beforeGb = ramFreeGb
        let saves = titleDataDir
        let running = gameRunning

        // Gracefully quit heavy non-essential apps on the main actor.
        let keepNames: Set<String> = [
            "Finder", "Terminal", "iTerm2", "Antigravity", "WinMac",
            "Activity Monitor", "System Settings", "iFans", "Macs Fan Control",
            "wine64-preloader", "wine"
        ]
        let quitTargets: Set<String> = [
            "Google Chrome", "Safari", "Firefox", "Arc", "Brave Browser", "Microsoft Edge",
            "Slack", "Discord", "Spotify", "WhatsApp", "Telegram", "Messages",
            "Photos", "Mail", "Calendar", "Notes", "Preview", "Music", "TV", "Books",
            "Podcasts", "Code", "Cursor", "Xcode", "Steam"
        ]
        var closedApps: [String] = []
        for app in NSWorkspace.shared.runningApplications {
            let name = app.localizedName ?? ""
            guard !name.isEmpty, !keepNames.contains(name) else { continue }
            if quitTargets.contains(name) {
                if app.terminate() { closedApps.append(name) }
            }
        }

        if running {
            _ = Self.sendLiveCommand("trim_ram", dir: saves)
        }

        worker.async {
            _ = Self.runQuick("/bin/sync", [])
            _ = Self.runQuick("/usr/bin/sudo", ["-n", "/usr/bin/purge"])
            Thread.sleep(forTimeInterval: 0.7)
            let after = Self.readMemoryStats()
            let deltaMb = Int(((after.freeGb - beforeGb) * 1024.0).rounded())
            let closedText = closedApps.isEmpty ? "no heavy apps open" : "closed \(closedApps.count) app(s)"
            let gainText = deltaMb > 0 ? ", +\(deltaMb) MB free" : ""
            let gameNote = running ? " + game cache trimmed" : ""
            DispatchQueue.main.async {
                self.busy = false
                self.ramFreeGb = after.freeGb
                self.ramFreePct = after.freePct
                self.swapUsedMb = after.swapMb
                self.actionMessage = "Free RAM: \(closedText)\(gainText)\(gameNote) (\(String(format: "%.1f", after.freeGb)) GB free)."
                self.refresh()
            }
        }
    }

    func freeCpuGpu() {
        let saves = titleDataDir
        if gameRunning {
            if Self.sendLiveCommand("trim_gpu", dir: saves) {
                actionMessage = "Sent live GPU/texture/cache trim to GTA VI (check status in ~1s)."
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { self.refresh() }
            } else {
                actionMessage = "Could not write live-cmd.txt in \(saves.path)."
            }
        } else {
            worker.async {
                _ = Self.runQuick("/bin/sync", [])
                let trimmedTemp = Self.cleanTempFiles(savesDir: saves)
                DispatchQueue.main.async {
                    self.actionMessage = trimmedTemp > 0
                        ? "Cleaned \(trimmedTemp) temporary file(s) from game temp folder."
                        : "Ready for game launch — GPU trims run live when GTA VI is active."
                    self.refresh()
                }
            }
        }
    }

    func setCoolMode(_ cool: Bool, session: Session) {
        setTargetFps(cool ? 24 : 40, session: session)
    }

    func setTargetFps(_ fps: Int, session: Session) {
        let saves = titleDataDir
        session.settings.extra["WINMAC_FRAME_HZ"] = String(fps)
        session.settings.extra["WINMAC_METALFX_FG"] = "0"
        if gameRunning {
            let cmd = fps <= 24 ? "cool=1" : "fps=\(fps)\nfg=0"
            _ = Self.sendLiveCommand(cmd, dir: saves)
            actionMessage = fps <= 24
                ? "Cool Mode ON (24 FPS, FG off) — lowering Mac power & heat now."
                : "Target FPS set to \(fps) FPS live (FG off)."
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.0) { self.refresh() }
        } else {
            actionMessage = "Target \(fps) FPS cap saved for next start."
        }
    }

    func boostTextures() {
        let saves = titleDataDir
        let profile = profileEnvUrl.path
        if gameRunning {
            _ = Self.sendLiveCommand("boost_textures", dir: saves)
            actionMessage = "Restored stream pool budget & evicted stale mips to sharpen world LODs."
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { self.refresh() }
        } else if FileManager.default.fileExists(atPath: profile) {
            try? FileManager.default.removeItem(atPath: profile)
            scriptProfileExists = false
            actionMessage = "Reset auto-tightened profile so next launch uses crisp world LODs."
        } else {
            actionMessage = "Pager floor fix active — buildings & textures stay sharp automatically."
        }
    }

    func resetTightenedProfile() {
        if FileManager.default.fileExists(atPath: profileEnvUrl.path) {
            try? FileManager.default.removeItem(atPath: profileEnvUrl.path)
            scriptProfileExists = false
            actionMessage = "Reset ~/.gtavi_profile.env back to clean defaults."
        }
    }

    func launchViaScript(mode: String) {
        guard hasLaunchScript, !gameRunning else { return }
        var args = [scriptUrl.path, mode, "--no-quit-apps"]
        args.append(useMods ? "--mods" : "--no-mods")
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/bin/bash")
        p.arguments = args
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        p.standardInput = FileHandle.nullDevice
        do {
            try p.run()
            actionMessage = "Launching GTA VI (\(mode)\(useMods ? " + mods" : ""))…"
            DispatchQueue.main.asyncAfter(deadline: .now() + 2.0) { self.refresh() }
        } catch {
            actionMessage = "Launch failed: \(error.localizedDescription)"
        }
    }

    func stopGame(session: Session) {
        if session.running {
            session.stop()
            actionMessage = "Stopping WinMac session…"
        } else {
            worker.async {
                _ = Self.runQuick("/usr/bin/pkill", ["-INT", "-f", "launch_gtavi.sh"])
                _ = Self.runQuick("/usr/bin/pkill", ["-TERM", "-f", "game_scarlett_master"])
                _ = Self.runQuick("/usr/bin/pkill", ["-TERM", "-f", "winmac\\.exe"])
                Thread.sleep(forTimeInterval: 1.0)
                DispatchQueue.main.async {
                    self.actionMessage = "Sent stop signal to running game session."
                    self.refresh()
                }
            }
        }
    }

    // MARK: - Helpers (off-main-thread safe)

    nonisolated private static func runQuick(_ path: String, _ args: [String]) -> String? {
        let p = Process()
        let out = Pipe()
        p.executableURL = URL(fileURLWithPath: path)
        p.arguments = args
        p.standardOutput = out
        p.standardError = FileHandle.nullDevice
        p.standardInput = FileHandle.nullDevice
        do {
            try p.run()
            let data = out.fileHandleForReading.readDataToEndOfFile()
            p.waitUntilExit()
            return String(decoding: data, as: UTF8.self)
        } catch {
            return nil
        }
    }

    nonisolated private static func sendLiveCommand(_ line: String, dir: URL) -> Bool {
        let fm = FileManager.default
        try? fm.createDirectory(at: dir, withIntermediateDirectories: true)
        let cmdUrl = dir.appendingPathComponent("live-cmd.txt")
        let tmpUrl = dir.appendingPathComponent("live-cmd.\(ProcessInfo.processInfo.processIdentifier).tmp")
        var body = (try? String(contentsOf: cmdUrl, encoding: .utf8)) ?? ""
        if !body.isEmpty && !body.hasSuffix("\n") { body += "\n" }
        body += line + "\n"
        do {
            try body.write(to: tmpUrl, atomically: true, encoding: .utf8)
            _ = try? fm.removeItem(at: cmdUrl)
            try fm.moveItem(at: tmpUrl, to: cmdUrl)
            return true
        } catch {
            try? fm.removeItem(at: tmpUrl)
            return false
        }
    }

    nonisolated private static func readMemoryStats() -> (freeGb: Double, freePct: Int, swapMb: Int) {
        var freePct = 0
        if let mp = runQuick("/usr/bin/memory_pressure", ["-Q"]) {
            for line in mp.split(separator: "\n") where line.contains("percentage:") {
                let digits = line.split(separator: ":").last?.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: "%", with: "") ?? ""
                freePct = Int(digits) ?? 0
            }
        }
        var freeBytes: Double = 0
        if let vm = runQuick("/usr/bin/vm_stat", []) {
            var pageSize: Double = 16384
            var freePages: Double = 0
            var inactivePages: Double = 0
            var speculativePages: Double = 0
            for line in vm.split(separator: "\n") {
                let s = String(line)
                if s.contains("page size of"), let p = s.split(separator: " ").compactMap({ Double($0) }).first {
                    pageSize = p
                } else if s.hasPrefix("Pages free:") {
                    freePages = Double(s.split(separator: ":").last?.trimmingCharacters(in: CharacterSet(charactersIn: " .")) ?? "") ?? 0
                } else if s.hasPrefix("Pages inactive:") {
                    inactivePages = Double(s.split(separator: ":").last?.trimmingCharacters(in: CharacterSet(charactersIn: " .")) ?? "") ?? 0
                } else if s.hasPrefix("Pages speculative:") {
                    speculativePages = Double(s.split(separator: ":").last?.trimmingCharacters(in: CharacterSet(charactersIn: " .")) ?? "") ?? 0
                }
            }
            freeBytes = (freePages + inactivePages + speculativePages) * pageSize
        }
        var swapMb = 0
        if let sw = runQuick("/usr/sbin/sysctl", ["-n", "vm.swapusage"]) {
            let parts = sw.split(whereSeparator: \.isWhitespace).map(String.init)
            if let idx = parts.firstIndex(of: "used"), idx + 2 < parts.count {
                let raw = parts[idx + 2]
                if raw.hasSuffix("G"), let v = Double(raw.dropLast()) { swapMb = Int((v * 1024).rounded()) }
                else if raw.hasSuffix("M"), let v = Double(raw.dropLast()) { swapMb = Int(v.rounded()) }
                else if raw.hasSuffix("K"), let v = Double(raw.dropLast()) { swapMb = Int((v / 1024).rounded()) }
            }
        }
        return (freeBytes / 1_073_741_824.0, freePct, swapMb)
    }

    nonisolated private static func readCpuPercent() -> Double {
        let cores = max(1, ProcessInfo.processInfo.activeProcessorCount)
        guard let ps = runQuick("/bin/ps", ["-A", "-o", "%cpu="]) else { return 0 }
        let total = ps.split(separator: "\n").reduce(0.0) { acc, line in
            acc + (Double(line.trimmingCharacters(in: .whitespaces)) ?? 0)
        }
        return min(100.0, total / Double(cores))
    }

    nonisolated private static func readThermalLimit() -> Int {
        guard let out = runQuick("/usr/bin/pmset", ["-g", "therm"]) else { return 100 }
        for line in out.split(separator: "\n") where line.contains("CPU_Speed_Limit") {
            if let eq = line.split(separator: "=").last,
               let n = Int(eq.trimmingCharacters(in: .whitespaces)) {
                return n
            }
        }
        return 100
    }

    nonisolated private static func readGameProcess() -> (running: Bool, cpuText: String) {
        let cores = max(1, ProcessInfo.processInfo.activeProcessorCount)
        guard let out = runQuick("/bin/ps", ["-A", "-o", "%cpu=,comm="]) else { return (false, "--") }
        var total = 0.0
        var seen = false
        for line in out.split(separator: "\n") {
            let s = String(line)
            if s.contains("game_scarlett_master") || s.contains("winmac.exe") {
                seen = true
                if let val = Double(s.trimmingCharacters(in: .whitespaces).split(whereSeparator: \.isWhitespace).first ?? "") {
                    total += val
                }
            }
        }
        let norm = min(100.0, total / Double(cores))
        return (seen, seen ? String(format: "%.0f%%", norm) : "--")
    }

    nonisolated private static func readLatestLogFps() -> String {
        let log = URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Dev/WinMac/bench-logs/latest.log")
        guard let fh = try? FileHandle(forReadingFrom: log) else { return "--" }
        defer { try? fh.close() }
        guard let end = try? fh.seekToEnd() else { return "--" }
        try? fh.seek(toOffset: end > 24000 ? end - 24000 : 0)
        guard let data = try? fh.read(upToCount: 24000) else { return "--" }
        let text = String(decoding: data, as: UTF8.self)
        for line in text.split(separator: "\n").reversed() where line.contains("metal frame summary") {
            if let r = line.range(of: "fps=") {
                let tail = line[r.upperBound...]
                let fps = tail.split(whereSeparator: \.isWhitespace).first.map(String.init) ?? ""
                if !fps.isEmpty { return fps }
            }
        }
        return "--"
    }

    nonisolated private static func readLiveStatus(dir: URL) -> (fpsCap: Int, gpuUsedMb: Int, gpuTargetMb: Int, streamUsedMb: Int, streamBudgetMb: Int, fpsText: String?) {
        let url = dir.appendingPathComponent("live-status.txt")
        guard let text = try? String(contentsOf: url, encoding: .utf8) else {
            return (0, 0, 0, 0, 0, nil)
        }
        var map: [String: String] = [:]
        for line in text.split(separator: "\n") {
            let parts = line.split(separator: "=", maxSplits: 1)
            if parts.count == 2 { map[String(parts[0])] = String(parts[1]) }
        }
        let updated = Double(map["updated"] ?? "") ?? 0
        let age = Date().timeIntervalSince1970 - updated
        guard age >= -5 && age <= 15 else { return (0, 0, 0, 0, 0, nil) }
        return (
            Int(map["fps_cap"] ?? "") ?? 0,
            Int(map["gpu_used_mb"] ?? "") ?? 0,
            Int(map["gpu_target_mb"] ?? "") ?? 0,
            Int(map["stream_used_mb"] ?? "") ?? 0,
            Int(map["stream_budget_mb"] ?? "") ?? 0,
            nil
        )
    }

    nonisolated private static func cleanTempFiles(savesDir: URL) -> Int {
        let tempDir = savesDir.appendingPathComponent("temp")
        let fm = FileManager.default
        guard let items = try? fm.contentsOfDirectory(at: tempDir, includingPropertiesForKeys: nil) else { return 0 }
        var removed = 0
        for item in items {
            if (try? fm.removeItem(at: item)) != nil { removed += 1 }
        }
        return removed
    }
}

struct QuickControlsDeck: View {
    @ObservedObject var sys: SystemControls
    @ObservedObject var session: Session
    var compact: Bool = false

    var body: some View {
        Panel {
            HStack {
                Label("Quick Optimize & Thermal Controls", systemImage: "bolt.shield.fill")
                    .font(.headline).foregroundStyle(mint)
                Spacer()
                Text(sys.gameRunning ? "GTA VI LIVE" : "IDLE")
                    .font(.caption.bold())
                    .padding(.horizontal, 8).padding(.vertical, 3)
                    .background((sys.gameRunning ? mint : Color.secondary).opacity(0.18), in: Capsule())
                    .foregroundStyle(sys.gameRunning ? mint : .secondary)
            }

            // Live telemetry pills
            LazyVGrid(columns: [GridItem(.adaptive(minimum: compact ? 120 : 145), spacing: 10)], spacing: 10) {
                MetricTile(title: "Free RAM", value: String(format: "%.1f GB (%d%%)", sys.ramFreeGb, sys.ramFreePct),
                           sub: "Swap \(sys.swapUsedMb) MB", accent: sys.ramFreePct < 20 ? .orange : mint)
                MetricTile(title: "CPU Load", value: String(format: "%.0f%%", sys.cpuPercent),
                           sub: sys.gameRunning ? "Game \(sys.gameCpu)" : "All cores", accent: sys.cpuPercent > 85 ? .orange : mint)
                MetricTile(title: "Thermal", value: sys.thermalText,
                           sub: sys.liveFpsCap > 0 ? "Cap \(sys.liveFpsCap) FPS" : "Keep fans high", accent: sys.thermalHot ? .red : mint)
                MetricTile(title: "Stream / GPU",
                           value: sys.streamBudgetMb > 0 ? "\(sys.streamUsedMb)/\(sys.streamBudgetMb) MB" : (sys.gameFps != "--" ? "\(sys.gameFps) FPS" : "--"),
                           sub: sys.gpuUsedMb > 0 ? String(format: "GPU %.1f/%.1f GB", Double(sys.gpuUsedMb)/1024.0, Double(sys.gpuTargetMb)/1024.0) : "FPS \(sys.gameFps)",
                           accent: mint)
            }

            // Action buttons
            LazyVGrid(columns: [GridItem(.adaptive(minimum: compact ? 135 : 155), spacing: 10)], spacing: 10) {
                ActionChip(title: "Free RAM", subtitle: "Quit idle apps + cache", icon: "memorychip", tint: mint) {
                    sys.freeRam()
                }.disabled(sys.busy)

                ActionChip(title: "Free CPU / GPU", subtitle: sys.gameRunning ? "Trim Metal & pools live" : "Clean temp caches", icon: "cpu", tint: .cyan) {
                    sys.freeCpuGpu()
                }

                ActionChip(title: "Reduce Temp", subtitle: "Drop to 24 FPS live", icon: "snowflake", tint: .blue) {
                    sys.setCoolMode(true, session: session)
                }

                ActionChip(title: "Boost 40 FPS", subtitle: "Push crisp 40Hz target", icon: "speedometer", tint: .green) {
                    sys.setTargetFps(40, session: session)
                }

                ActionChip(title: "Lock 30 FPS", subtitle: "Steady smooth fallback", icon: "gauge.medium", tint: .mint) {
                    sys.setTargetFps(30, session: session)
                }

                ActionChip(title: "Fix Blurry World", subtitle: "Refresh stream & LODs", icon: "sparkles.tv", tint: .yellow) {
                    sys.boostTextures()
                }

                if sys.gameRunning {
                    ActionChip(title: "Stop Game", subtitle: "Quit cleanly", icon: "stop.circle.fill", tint: .red) {
                        sys.stopGame(session: session)
                    }
                } else if sys.scriptProfileExists {
                    ActionChip(title: "Reset Profile", subtitle: "Clear tightened limits", icon: "arrow.counterclockwise", tint: .orange) {
                        sys.resetTightenedProfile()
                    }
                }
            }

            if !compact && sys.hasLaunchScript && !sys.gameRunning {
                Divider()
                HStack(spacing: 10) {
                    Text("Fast Terminal Launcher:").font(.callout.bold()).foregroundStyle(.secondary)
                    Toggle("Kerosene Mods", isOn: $sys.useMods).toggleStyle(.checkbox)
                    Spacer()
                }
                HStack(spacing: 8) {
                    Button("Pure 2K (1440p)") { sys.launchViaScript(mode: "--2k") }.buttonStyle(.bordered)
                    Button("2K + FSR4") { sys.launchViaScript(mode: "--2k-fsr") }.buttonStyle(.bordered)
                    Button("Crisp Default") { sys.launchViaScript(mode: "--balanced") }.buttonStyle(.borderedProminent)
                    Button("Cool (24Hz)") { sys.launchViaScript(mode: "--cool") }.buttonStyle(.bordered)
                }
            }

            Text(sys.actionMessage)
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct MetricTile: View {
    let title: String
    let value: String
    let sub: String
    let accent: Color

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title.uppercased()).font(.system(size: 10, weight: .semibold)).foregroundStyle(.secondary)
            Text(value).font(.system(size: 14, weight: .bold)).foregroundStyle(accent).lineLimit(1)
            Text(sub).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
        }
        .padding(10).frame(maxWidth: .infinity, alignment: .leading)
        .background(ink.opacity(0.65), in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(.white.opacity(0.06)))
    }
}

private struct ActionChip: View {
    let title: String
    let subtitle: String
    let icon: String
    let tint: Color
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: icon).font(.title3).foregroundStyle(tint).frame(width: 24)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.callout.bold()).foregroundStyle(.white).lineLimit(1)
                    Text(subtitle).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
            }
            .padding(10).frame(maxWidth: .infinity, alignment: .leading)
            .background(tint.opacity(0.12), in: RoundedRectangle(cornerRadius: 10))
            .overlay(RoundedRectangle(cornerRadius: 10).stroke(tint.opacity(0.28)))
        }
        .buttonStyle(.plain)
    }
}

struct MenuBarControlsView: View {
    @ObservedObject var sys: SystemControls
    @ObservedObject var session: Session
    var openMain: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("WinMac Controls", systemImage: "mountain.2.fill").font(.headline).foregroundStyle(mint)
                Spacer()
                Text(sys.thermalText).font(.caption.bold()).foregroundStyle(sys.thermalHot ? .red : mint)
            }
            HStack(spacing: 12) {
                Text(String(format: "RAM %.1fG free", sys.ramFreeGb))
                Text(String(format: "CPU %.0f%%", sys.cpuPercent))
                Text("FPS \(sys.gameFps)")
            }.font(.caption.monospacedDigit()).foregroundStyle(.secondary)
            Divider()
            Button { sys.freeRam() } label: {
                Label("Free RAM (Close Idle Apps)", systemImage: "memorychip").frame(maxWidth: .infinity, alignment: .leading)
            }.buttonStyle(.borderedProminent).disabled(sys.busy)
            Button { sys.freeCpuGpu() } label: {
                Label("Free CPU / GPU Textures & Pools", systemImage: "cpu").frame(maxWidth: .infinity, alignment: .leading)
            }.buttonStyle(.bordered)
            HStack(spacing: 6) {
                Button("Cool 24") { sys.setTargetFps(24, session: session) }.buttonStyle(.bordered)
                Button("30 FPS") { sys.setTargetFps(30, session: session) }.buttonStyle(.bordered)
                Button("40 FPS") { sys.setTargetFps(40, session: session) }.buttonStyle(.borderedProminent)
            }
            Button { sys.boostTextures() } label: {
                Label("Fix Blurry World / Boost Stream", systemImage: "sparkles.tv").frame(maxWidth: .infinity, alignment: .leading)
            }.buttonStyle(.bordered)
            if sys.gameRunning {
                Button(role: .destructive) { sys.stopGame(session: session) } label: {
                    Label("Stop Game Cleanly", systemImage: "stop.circle.fill").frame(maxWidth: .infinity, alignment: .leading)
                }.buttonStyle(.bordered)
            }
            Divider()
            Text(sys.actionMessage).font(.caption2).foregroundStyle(.secondary).lineLimit(2)
            Button("Open Full WinMac Panel") { openMain() }.buttonStyle(.link)
        }
        .padding(14)
        .frame(width: 290)
        .onAppear { sys.startMonitoring(savesFolder: session.savesFolder) }
    }
}
