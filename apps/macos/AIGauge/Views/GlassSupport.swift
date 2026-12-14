import SwiftUI

// macOS 26.0+ 专属 Liquid Glass 视觉辅助扩展（已移除旧系统降级分支）
extension View {
    func gaugeGlass(
        cornerRadius: CGFloat,
        tint: Color? = nil,
        interactive: Bool = false
    ) -> some View {
        // 将玻璃层放到 background 并禁用命中测试，避免拦截子控件的鼠标点击事件
        background {
            Color.clear
                .glassEffect(
                    Glass.regular.tint(tint).interactive(interactive),
                    in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                )
                .allowsHitTesting(false)
        }
        .clipShape(RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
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
