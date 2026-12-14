import SwiftUI

// macOS 26.0+ 专属 Liquid Glass 视觉辅助扩展（已移除旧系统降级分支）
extension View {
    func gaugeGlass(
        cornerRadius: CGFloat,
        tint: Color? = nil,
        interactive: Bool = false
    ) -> some View {
        glassEffect(
            Glass.regular.tint(tint).interactive(interactive),
            in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        )
    }

    @ViewBuilder
    func gaugeButtonStyle(prominent: Bool = false) -> some View {
        if prominent {
            buttonStyle(.glassProminent)
        } else {
            buttonStyle(.glass)
        }
    }
}

struct GlassGroup<Content: View>: View {
    @ViewBuilder let content: Content

    init(@ViewBuilder content: () -> Content) {
        self.content = content()
    }

    var body: some View {
        GlassEffectContainer(spacing: 10) {
            content
        }
    }
}
