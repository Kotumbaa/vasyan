import SwiftUI
import CryptoKit
import ImageIO

// Decode thumbnails off the main thread. The list, player and lock screen share requests.
actor Pictures {
    static let shared = Pictures()
    private let cache = NSCache<NSString, UIImage>()
    private var tasks: [String: Task<UIImage?, Never>] = [:]
    private let root = URL.cachesDirectory.appendingPathComponent("Artwork")
    private init() {
        cache.totalCostLimit = 40 * 1024 * 1024
        try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    }
    private func location(_ song: Track) -> URL {
        root.appendingPathComponent(SHA256.hash(data: Data(song.id.utf8)).map { String(format: "%02x", $0) }.joined())
    }
    private nonisolated static func thumbnail(_ data: Data, pixels: Int) -> UIImage? {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil),
              let image = CGImageSourceCreateThumbnailAtIndex(src, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: pixels
              ] as CFDictionary) else { return nil }
        return UIImage(cgImage: image)
    }
    func load(_ song: Track, large: Bool) async -> UIImage? {
        let key = song.id + (large ? "/large" : "/small")
        if let image = cache.object(forKey: key as NSString) { return image }
        if let task = tasks[key] { return await task.value }
        let file = location(song)
        let task = Task.detached(priority: .userInitiated) { () -> UIImage? in
            let pixels = large ? 1024 : 176
            if let data = try? Data(contentsOf: file), let image = Self.thumbnail(data, pixels: pixels) { return image }
            guard let url = song.artwork, let (data, _) = try? await URLSession.shared.data(from: url) else { return nil }
            return Self.thumbnail(data, pixels: pixels)
        }
        tasks[key] = task
        let image = await task.value
        tasks[key] = nil
        if let image, let cg = image.cgImage {
            cache.setObject(image, forKey: key as NSString, cost: cg.bytesPerRow * cg.height)
        }
        return image
    }

    func save(_ song: Track, embedded: Data? = nil) async {
        let image: UIImage?
        if let embedded { image = Self.thumbnail(embedded, pixels: 1024) }
        else { image = await load(song, large: true) }
        if let bytes = image?.jpegData(compressionQuality: 0.85) {
            try? bytes.write(to: location(song), options: .atomic)
        }
    }

    func remove(_ song: Track) {
        try? FileManager.default.removeItem(at: location(song))
        for key in ["/large","/small"] { cache.removeObject(forKey: (song.id + key) as NSString) }
    }
}

struct Artwork: View {
    let track: Track
    var radius: CGFloat = 10
    var large = false
    @ViewState private var photo: UIImage?
    var body: some View {
        Color.clear.aspectRatio(1, contentMode: .fit)
            .overlay {
                if let photo {
                    Image(uiImage: photo).resizable().scaledToFill().transition(.opacity)
                } else {
                    Color(white: 0.19)
                        .overlay { Image(systemName: "waveform").resizable().scaledToFit().scaleEffect(0.42).foregroundStyle(.white) }
                }
            }.clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
            .task(id: track.id) {
                photo = nil
                let next = await Pictures.shared.load(track, large: large)
                if !Task.isCancelled { photo = next }
            }.accessibilityHidden(true)
    }
}

struct Ambient: View {
    let song: Track
    @AppStorage("opaqueBackground") private var solid = false
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.accessibilityReduceTransparency) var opaque
    var body: some View {
        GeometryReader { geo in
            ZStack {
                ink
                if !opaque && !solid {
                    Artwork(track: song, radius: 0).frame(width: max(geo.size.width, geo.size.height) * 1.3)
                        .blur(radius: 80).saturation(1.35).opacity(0.64)
                        .id(song.id).transition(.opacity)
                }
                LinearGradient(colors: [.black.opacity(0.08), .black.opacity(0.22), .black.opacity(0.55)],
                               startPoint: .top, endPoint: .bottom)
            }.frame(width: geo.size.width, height: geo.size.height).clipped()
                .animation(still ? nil : .easeInOut(duration: 0.48), value: song.id)
        }.ignoresSafeArea()
    }
}

// AppKit on Mac and SwiftUI on iPhone own the material. The cover supplies its colour.
struct MusicBackdrop: View {
    @EnvironmentObject private var player: Player
    @Environment(\.accessibilityReduceTransparency) private var opaque
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.colorScheme) private var scheme
    @AppStorage("opaqueBackground") private var solid = false

    var body: some View {
        canvas.overlay {
            if !opaque && !solid, let track = player.track {
                GeometryReader { geo in
                    Artwork(track: track, radius: 0)
                        .frame(width: geo.size.width * 1.3)
                        .blur(radius: 64).saturation(1.25)
                        .opacity(scheme == .dark ? 0.32 : 0.16)
                        .frame(width: geo.size.width, height: geo.size.height, alignment: .top)
                        .offset(y: -geo.size.width * 0.36)
                        .mask(LinearGradient(colors: [.white, .clear], startPoint: .top, endPoint: .bottom))
                        .id(track.id).transition(.opacity)
                }.clipped()
            }
        }
        .animation(still ? nil : .easeInOut(duration: 0.5), value: player.track?.id)
        .ignoresSafeArea().allowsHitTesting(false).accessibilityHidden(true)
    }
}

private struct WindowMaterial: ViewModifier {
    let radius: CGFloat
    @Environment(\.accessibilityReduceTransparency) private var opaque
    @AppStorage("opaqueBackground") private var solid = false
    @ViewBuilder func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        if opaque || solid {
            content.background(Color(uiColor: .secondarySystemGroupedBackground), in: shape)
        } else if #available(iOS 26, *) {
            content.glassEffect(.regular, in: shape)
        } else {
            content.background(.regularMaterial, in: shape)
        }
    }
}

extension View {
    func windowMaterial(_ radius: CGFloat = 24) -> some View {
        modifier(WindowMaterial(radius: radius))
    }
}

struct MusicPress: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var still
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .opacity(configuration.isPressed ? 0.76 : 1)
            .scaleEffect(configuration.isPressed && !still ? 0.96 : 1)
            .animation(still ? nil : .spring(duration: 0.22, bounce: 0.12), value: configuration.isPressed)
    }
}
