// Shows three pages, and records them with the real shortcuts. Used by try.sh.
import AppKit

let pages = [
  "Orders\n\nOrder 4471 is waiting for payment\nTotal: 129.00 EUR",
  "Checkout\n\nPostcode is not valid\nPlease check the delivery address",
  "Receipt\n\nThank you for order 4471\nIt arrives on Thursday",
]

func wait(_ seconds: Double) { RunLoop.main.run(until: Date(timeIntervalSinceNow: seconds)) }

func point(_ x: Int) {
  let at = CGPoint(x: x, y: 280)
  CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: at, mouseButton: .left)!
    .post(tap: .cghidEventTap)
  wait(0.05)
}

func key(_ code: CGKeyCode, down: Bool) {
  let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
  event.flags = [.maskControl, .maskAlternate]
  event.post(tap: .cghidEventTap)
}

func press(_ code: CGKeyCode) {
  key(code, down: true)
  wait(0.1)
  key(code, down: false)
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let frame = NSScreen.main!.frame
let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
let label = NSTextField(wrappingLabelWithString: pages[0])
label.font = .systemFont(ofSize: 36)
label.textColor = .black
label.frame = NSRect(x: 120, y: 120, width: frame.width - 240, height: frame.height - 300)
window.backgroundColor = .white
window.contentView!.addSubview(label)
window.orderFrontRegardless()
app.activate(ignoringOtherApps: true)
wait(2)

func say(_ text: String) { print(Date().formatted(date: .omitted, time: .standard), text) }

let (r, h): (CGKeyCode, CGKeyCode) = (15, 4)
press(r)
wait(4)
label.stringValue = pages[1]
say("second page")
let lookhere = NSWorkspace.shared.runningApplications.first { $0.localizedName == "Lookhere" }
say("In front: \(NSWorkspace.shared.frontmostApplication?.localizedName ?? "nothing")")
say("Lookhere is hidden: \(lookhere?.isHidden.description ?? "not found")")
point(130)
wait(3)
key(h, down: true)
for step in 0..<40 {
  point(130 + 10 * step)
}
key(h, down: false)
wait(3)
label.stringValue = pages[2]
say("third page")
wait(4)
try Process.run(URL(fileURLWithPath: "/usr/sbin/screencapture"), arguments: ["-x", CommandLine.arguments[1]])
wait(1)
press(r)
wait(1)
