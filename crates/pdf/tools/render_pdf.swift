import Foundation
import AppKit
import CoreGraphics
import CoreText

struct ColorRGB {
    var r: CGFloat
    var g: CGFloat
    var b: CGFloat
    init(_ hex: String) {
        var h = hex.trimmingCharacters(in: CharacterSet(charactersIn: "#"))
        if h.count == 3 {
            h = h.map { "\($0)\($0)" }.joined()
        }
        var v: UInt64 = 0
        Scanner(string: h).scanHexInt64(&v)
        r = CGFloat((v >> 16) & 0xff) / 255
        g = CGFloat((v >> 8) & 0xff) / 255
        b = CGFloat(v & 0xff) / 255
    }
    var cg: CGColor { CGColor(srgbRed: r, green: g, blue: b, alpha: 1) }
    func ns(_ a: CGFloat = 1) -> NSColor { NSColor(srgbRed: r, green: g, blue: b, alpha: a) }
}

func pickFont(names: [String], size: CGFloat) -> CTFont {
    var ch: UniChar = 0x4e00
    for n in names {
        let f = CTFontCreateWithName(n as CFString, size, nil)
        var glyph: CGGlyph = 0
        if CTFontGetGlyphsForCharacters(f, &ch, &glyph, 1), glyph != 0 {
            return f
        }
    }
    return CTFontCreateWithName("Songti SC" as CFString, size, nil)
}

func num(_ v: Any?) -> CGFloat {
    if let d = v as? Double { return CGFloat(d) }
    if let i = v as? Int { return CGFloat(i) }
    if let n = v as? NSNumber { return CGFloat(n.doubleValue) }
    return 0
}
func str(_ v: Any?) -> String { v as? String ?? "" }

func drawGlyph(ctx: CGContext, pageH: CGFloat, fonts: [String], ch: String, x: CGFloat, y: CGFloat, size: CGFloat, color: String) {
    let f = pickFont(names: fonts, size: size)
    let attrs: [NSAttributedString.Key: Any] = [.font: f, .foregroundColor: ColorRGB(color).ns()]
    let line = CTLineCreateWithAttributedString(NSAttributedString(string: ch, attributes: attrs))
    var ascent: CGFloat = 0, descent: CGFloat = 0, leading: CGFloat = 0
    let width = CTLineGetTypographicBounds(line, &ascent, &descent, &leading)
    ctx.saveGState()
    ctx.textMatrix = .identity
    ctx.translateBy(x: x - width / 2, y: pageH - y)
    CTLineDraw(line, ctx)
    ctx.restoreGState()
}

func drawLine(ctx: CGContext, pageH: CGFloat, x1: CGFloat, y1: CGFloat, x2: CGFloat, y2: CGFloat, w: CGFloat, color: String) {
    ctx.saveGState()
    ctx.setStrokeColor(ColorRGB(color).cg)
    ctx.setLineWidth(w)
    ctx.setLineCap(.round)
    ctx.move(to: CGPoint(x: x1, y: pageH - y1))
    ctx.addLine(to: CGPoint(x: x2, y: pageH - y2))
    ctx.strokePath()
    ctx.restoreGState()
}

func drawCircle(ctx: CGContext, pageH: CGFloat, x: CGFloat, y: CGFloat, r: CGFloat, filled: Bool, color: String, sw: CGFloat) {
    let rect = CGRect(x: x - r, y: pageH - y - r, width: 2 * r, height: 2 * r)
    ctx.saveGState()
    if filled {
        ctx.setFillColor(ColorRGB(color).cg)
        ctx.fillEllipse(in: rect)
    } else {
        ctx.setStrokeColor(ColorRGB(color).cg)
        ctx.setLineWidth(sw > 0 ? sw : max(0.4, r * 0.35))
        ctx.strokeEllipse(in: rect)
    }
    ctx.restoreGState()
}

func drawPolygon(ctx: CGContext, pageH: CGFloat, pts: [[CGFloat]], fill: String?, stroke: String?, sw: CGFloat) {
    guard pts.count >= 3 else { return }
    ctx.saveGState()
    ctx.beginPath()
    ctx.move(to: CGPoint(x: pts[0][0], y: pageH - pts[0][1]))
    for p in pts.dropFirst() { ctx.addLine(to: CGPoint(x: p[0], y: pageH - p[1])) }
    ctx.closePath()
    if let fill, !fill.isEmpty {
        ctx.setFillColor(ColorRGB(fill).cg)
        if let stroke, !stroke.isEmpty {
            ctx.setStrokeColor(ColorRGB(stroke).cg)
            ctx.setLineWidth(sw)
            ctx.drawPath(using: .fillStroke)
        } else { ctx.fillPath() }
    } else if let stroke, !stroke.isEmpty {
        ctx.setStrokeColor(ColorRGB(stroke).cg)
        ctx.setLineWidth(sw)
        ctx.strokePath()
    }
    ctx.restoreGState()
}

func drawStampCmds(ctx: CGContext, fonts: [String], cmds: [[String: Any]]) {
    for item in cmds {
        switch str(item["t"]) {
        case "g":
            let x = num(item["x"]), y = num(item["y"]), size = num(item["s"])
            let f = pickFont(names: fonts, size: size)
            let attrs: [NSAttributedString.Key: Any] = [.font: f, .foregroundColor: ColorRGB(str(item["col"])).ns()]
            let line = CTLineCreateWithAttributedString(NSAttributedString(string: str(item["c"]), attributes: attrs))
            var ascent: CGFloat = 0, descent: CGFloat = 0, leading: CGFloat = 0
            let width = CTLineGetTypographicBounds(line, &ascent, &descent, &leading)
            ctx.saveGState()
            ctx.textMatrix = .identity
            ctx.translateBy(x: x - width / 2, y: y)
            CTLineDraw(line, ctx)
            ctx.restoreGState()
        case "rect":
            let rect = CGRect(x: num(item["x"]), y: num(item["y"]), width: num(item["w"]), height: num(item["h"]))
            let rx = num(item["rx"])
            ctx.saveGState()
            let path = rx > 0
                ? CGPath(roundedRect: rect, cornerWidth: rx, cornerHeight: rx, transform: nil)
                : CGPath(rect: rect, transform: nil)
            ctx.addPath(path)
            let fill = str(item["fill"]), stroke = str(item["stroke"])
            if !fill.isEmpty && fill != "none" {
                ctx.setFillColor(ColorRGB(fill).cg)
                if !stroke.isEmpty && stroke != "none" {
                    ctx.setStrokeColor(ColorRGB(stroke).cg)
                    ctx.setLineWidth(num(item["sw"]))
                    ctx.drawPath(using: .fillStroke)
                } else { ctx.fillPath() }
            } else if !stroke.isEmpty && stroke != "none" {
                ctx.setStrokeColor(ColorRGB(stroke).cg)
                ctx.setLineWidth(num(item["sw"]))
                ctx.strokePath()
            }
            ctx.restoreGState()
        case "ellipse":
            let cx = num(item["x"]), cy = num(item["y"]), rx = num(item["rx"]), ry = num(item["ry"])
            let rect = CGRect(x: cx - rx, y: cy - ry, width: 2 * rx, height: 2 * ry)
            ctx.saveGState()
            let fill = str(item["fill"]), stroke = str(item["stroke"])
            if !fill.isEmpty && fill != "none" {
                ctx.setFillColor(ColorRGB(fill).cg)
                ctx.fillEllipse(in: rect)
            }
            if !stroke.isEmpty && stroke != "none" {
                ctx.setStrokeColor(ColorRGB(stroke).cg)
                ctx.setLineWidth(num(item["sw"]))
                ctx.strokeEllipse(in: rect)
            }
            ctx.restoreGState()
        default: break
        }
    }
}

func drawItems(ctx: CGContext, pageH: CGFloat, fonts: [String], items: [[String: Any]]) {
    for item in items {
        switch str(item["t"]) {
        case "g":
            drawGlyph(ctx: ctx, pageH: pageH, fonts: fonts, ch: str(item["c"]),
                      x: num(item["x"]), y: num(item["y"]), size: num(item["s"]), color: str(item["col"]))
        case "l":
            drawLine(ctx: ctx, pageH: pageH, x1: num(item["x1"]), y1: num(item["y1"]),
                     x2: num(item["x2"]), y2: num(item["y2"]), w: num(item["w"]), color: str(item["col"]))
        case "c":
            drawCircle(ctx: ctx, pageH: pageH, x: num(item["x"]), y: num(item["y"]), r: num(item["r"]),
                       filled: (item["fill"] as? Bool) ?? false, color: str(item["col"]), sw: num(item["sw"]))
        case "p":
            let raw = item["pts"] as? [[Any]] ?? []
            let pts: [[CGFloat]] = raw.map { $0.map { num($0) } }
            drawPolygon(ctx: ctx, pageH: pageH, pts: pts, fill: item["fill"] as? String,
                        stroke: item["stroke"] as? String, sw: num(item["sw"]))
        case "stamp":
            let cx = num(item["x"]), cy = num(item["y"])
            let w = num(item["w"]), h = num(item["h"])
            let rot = num(item["rot"]) * .pi / 180
            let op = num(item["op"])
            let cmds = item["cmds"] as? [[String: Any]] ?? []
            let stampFonts = (item["fonts"] as? [String]) ?? fonts
            ctx.saveGState()
            if str(item["blend"]) == "multiply" { ctx.setBlendMode(.multiply) }
            ctx.setAlpha(op > 0 ? op : 1)
            ctx.translateBy(x: cx, y: pageH - cy)
            ctx.rotate(by: -rot)
            ctx.scaleBy(x: w / 100, y: -(h / 100))
            ctx.translateBy(x: -50, y: -50)
            drawStampCmds(ctx: ctx, fonts: stampFonts, cmds: cmds)
            ctx.restoreGState()
        default: break
        }
    }
}

let args = CommandLine.arguments
guard args.count >= 3 else {
    fputs("usage: render_pdf <scene.json> <out.pdf>\n", stderr)
    exit(2)
}
let sceneURL = URL(fileURLWithPath: args[1])
let outURL = URL(fileURLWithPath: args[2])
let data = try Data(contentsOf: sceneURL)
let obj = try JSONSerialization.jsonObject(with: data, options: [])
guard let root = obj as? [String: Any],
      let pages = root["pages"] as? [[String: Any]],
      !pages.isEmpty else {
    fputs("no pages\n", stderr)
    exit(1)
}

var mediaBox = CGRect(x: 0, y: 0, width: num(pages[0]["w"]), height: num(pages[0]["h"]))
guard let ctx = CGContext(outURL as CFURL, mediaBox: &mediaBox, nil) else {
    fputs("cannot create pdf\n", stderr)
    exit(1)
}
for page in pages {
    let w = num(page["w"]), h = num(page["h"])
    let box = CGRect(x: 0, y: 0, width: w, height: h)
    ctx.beginPDFPage([kCGPDFContextMediaBox as String: box] as CFDictionary)
    if let paper = page["paper"] as? String, !paper.isEmpty {
        ctx.setFillColor(ColorRGB(paper).cg)
        ctx.fill(box)
    }
    let fonts = (page["fonts"] as? [String]) ?? ["Songti SC", "STSong"]
    let items = (page["items"] as? [[String: Any]]) ?? []
    drawItems(ctx: ctx, pageH: h, fonts: fonts, items: items)
    ctx.endPDFPage()
}
ctx.closePDF()
