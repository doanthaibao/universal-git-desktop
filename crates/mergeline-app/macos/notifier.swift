// The app's notifications on macOS: a small helper inside the app's bundle.
//
// macOS shows a notification under the name of the app that posts it, and
// tells that app when it is clicked. The main program is not written against
// those system interfaces, so this helper is: it posts under the app's own
// name and icon, and when a notification is clicked — macOS starts it again
// for that — it writes which request the notification was about where the
// main program looks, and brings the main program forward.
//
//   notifier post <title> <subtitle> <body> [<request> <click-file>]
//
// prints one word: posted, denied (notifications are off for the app),
// undecided (the user has not yet answered macOS's question), or failed.
//
//   notifier status
//
// prints allowed, denied or "not asked".

import AppKit
import UserNotifications

final class Notifier: NSObject, NSApplicationDelegate, UNUserNotificationCenterDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        let arguments = CommandLine.arguments
        if arguments.count >= 5, arguments[1] == "post" {
            post(arguments, with: center)
        } else if arguments.count >= 2, arguments[1] == "status" {
            // Whether macOS lets the app notify: allowed, denied, or not asked.
            center.getNotificationSettings { settings in
                switch settings.authorizationStatus {
                case .authorized, .provisional: print("allowed")
                case .denied: print("denied")
                default: print("not asked")
                }
                exit(0)
            }
        } else {
            // Started by macOS for a click: it arrives through the delegate
            // below. If none does, there is nothing to stay for.
            DispatchQueue.main.asyncAfter(deadline: .now() + 10) { exit(0) }
        }
    }

    private func post(_ arguments: [String], with center: UNUserNotificationCenter) {
        // The question macOS asks the first time waits for the user; this
        // run does not wait with it for ever.
        DispatchQueue.main.asyncAfter(deadline: .now() + 45) {
            print("undecided")
            exit(3)
        }
        center.requestAuthorization(options: [.alert, .sound]) { granted, error in
            guard granted else {
                // macOS's own reason, when it gives one, after the word.
                print("denied" + (error.map { ": \($0.localizedDescription)" } ?? ""))
                exit(2)
            }
            let content = UNMutableNotificationContent()
            content.title = arguments[2]
            content.subtitle = arguments[3]
            content.body = arguments[4]
            content.sound = .default
            if arguments.count >= 7 {
                content.userInfo = ["request": arguments[5], "clickFile": arguments[6]]
            }
            let request = UNNotificationRequest(
                identifier: UUID().uuidString, content: content, trigger: nil)
            center.add(request) { error in
                if let error {
                    print("failed: \(error.localizedDescription)")
                    exit(1)
                }
                print("posted")
                exit(0)
            }
        }
    }

    // A notification was clicked.
    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler done: @escaping () -> Void
    ) {
        let about = response.notification.request.content.userInfo
        if response.actionIdentifier == UNNotificationDefaultActionIdentifier,
            let request = about["request"] as? String,
            let file = about["clickFile"] as? String
        {
            try? request.write(toFile: file, atomically: true, encoding: .utf8)
        }
        // The helper lives at <App>.app/Contents/Helpers/<Helper>.app.
        let app = Bundle.main.bundleURL
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
        let forward = NSWorkspace.OpenConfiguration()
        forward.activates = true
        NSWorkspace.shared.openApplication(at: app, configuration: forward) { _, _ in
            done()
            exit(0)
        }
    }

    // Shown even in the unlikely case that the helper is in front.
    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler show: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        show([.banner, .sound])
    }
}

let application = NSApplication.shared
let notifier = Notifier()
application.delegate = notifier
application.setActivationPolicy(.accessory)
application.run()
