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
                    LinearGradient(colors: [.indigo, mint.opacity(0.52), ink], startPoint: .topLeading, endPoint: .bottomTrailing)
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
    @Environment(\.accessibilityReduceTransparency) var opaque
    var body: some View {
        GeometryReader { geo in
            ZStack {
                ink
                if !opaque {
                    Artwork(track: song, radius: 0).frame(width: max(geo.size.width, geo.size.height) * 1.3)
                        .blur(radius: 80).saturation(1.35).opacity(0.64)
                        .id(song.id).transition(.opacity)
                }
                LinearGradient(colors: [.black.opacity(0.08), .black.opacity(0.22), .black.opacity(0.55)],
                               startPoint: .top, endPoint: .bottom)
            }.frame(width: geo.size.width, height: geo.size.height).clipped()
                .animation(.easeInOut(duration: 0.48), value: song.id)
        }.ignoresSafeArea()
    }
}
