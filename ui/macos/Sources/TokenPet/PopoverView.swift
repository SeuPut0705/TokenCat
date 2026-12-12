import SwiftUI

struct PopoverView: View {
    @ObservedObject var store: PetStore
    @State private var settings = false
    @State private var metrics: SystemMetrics?
    private var language: Language { store.language }

    var body: some View {
        VStack(spacing: 12) {
            HStack {
                Text("TokenPet").font(.system(.title2, design: .rounded, weight: .bold))
                    .help(language.text("토큰펫", "TokenPet"))
                Spacer()
                SegmentedToggle(label: "TokenPet", selection: $settings, values: [false, true]) {
                    $0 ? language.text("설정", "Settings") : language.text("라이브", "Live")
                }
                .frame(width: 148)
            }
            if let problem = store.problem {
                HStack {
                    Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    Text(problem).lineLimit(2).font(.caption).help(problem)
                    Spacer()
                    if store.config != nil {
                        Button { store.problem = nil } label: { Image(systemName: "xmark") }
                            .buttonStyle(.plain)
                    }
                }
            }
            if settings { preferences } else { dashboard }
            Divider()
            HStack(spacing: 8) {
                Text("v" + store.version)
                Spacer()
                if !settings, let metrics {
                    Text("CPU \(metrics.cpu_percent)%  RAM \(metrics.ram_percent)%  " +
                         language.text("디스크", "Disk") + " \(metrics.disk_percent)%")
                        .monospacedDigit()
                }
                Spacer()
                Button(language.text("종료", "Quit")) { NSApp.terminate(nil) }
                    .buttonStyle(.plain).keyboardShortcut("q")
            }
            .font(.caption).foregroundStyle(.secondary)
        }
        .padding(16)
        .frame(width: 360, height: 478, alignment: .top)
        .background(Vibrancy())
    }

    private var dashboard: some View {
        let sessions = store.snapshot?.sessions.filter { $0.state != "done" } ?? []
        return VStack(spacing: 10) {
            PetStageCard(pet: store.pet, motion: store.motion, language: language,
                         working: store.snapshot?.working_session_count ?? 0)
            MetricStrip(snapshot: store.snapshot, language: language)
            if store.update?.update_available == true {
                PillContainer { UpdateBanner(store: store) }
            }
            Text(language.text("실시간 세션", "Live sessions"))
                .font(.headline).frame(maxWidth: .infinity, alignment: .leading)
            if sessions.isEmpty {
                Text(language.text("진행 중인 세션이 없습니다", "No open sessions"))
                    .foregroundStyle(.secondary).frame(maxHeight: .infinity)
            } else {
                ScrollView {
                    LazyVStack(spacing: 0) {
                        ForEach(sessions) { session in
                            SessionRow(session: session, language: language)
                            if session.id != sessions.last?.id { Divider() }
                        }
                    }
                }
            }
        }
        .task(id: store.config != nil) {
            guard store.config != nil else { return }
            while !Task.isCancelled {
                metrics = try? await store.bridge.metrics()
                do { try await Task.sleep(for: .seconds(2)) } catch { break }
            }
        }
    }

    private var preferences: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(language.text("테마", "Theme"))
                Spacer()
                SegmentedToggle(label: language.text("테마", "Theme"), selection: $store.theme,
                                values: Theme.allCases) { $0.title(language) }
                    .frame(width: 225)
            }
            HStack {
                Text(language.text("언어", "Language"))
                Spacer()
                SegmentedToggle(label: language.text("언어", "Language"),
                                selection: Binding(get: { language }, set: store.saveLanguage),
                                values: [Language.ko, .en]) { $0 == .ko ? "한국어" : "English" }
                    .disabled(store.config == nil || store.saving).frame(width: 225)
            }
            Divider()
            Text(language.text("캐릭터", "Character"))
            LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: 3), spacing: 8) {
                ForEach(Pet.allCases, id: \.self) { pet in
                    PetSkinCard(pet: pet, language: language, selection: $store.pet)
                }
            }
            Spacer(minLength: 0)
            PillContainer { UpdateBanner(store: store) }
        }
    }
}
