import XCTest

/// Opt-in checks of how iOS presents a prompt notification. The app posts a
/// local notification through the same code the service extension uses.
final class NotificationTests: XCTestCase {
    func testWriteInStaysVisibleAboveKeyboard() {
        continueAfterFailure = false
        for ui in ["codex", "claude", "antigravity"] {
            let app = XCUIApplication()
            app.launchEnvironment["CRABIGATOR_TEST_LAYOUT"] = "1"
            app.launchEnvironment["CRABIGATOR_TEST_OPEN"] = "session"
            app.launchEnvironment["CRABIGATOR_TEST_WRITE_IN"] = ui
            app.launch()
            let panel = app.scrollViews["Prompt panel"]
            let field = app.textViews["Your answer"]
            let keyboard = app.keyboards.firstMatch
            XCTAssertTrue(panel.waitForExistence(timeout: 8))
            XCTAssertTrue(field.waitForExistence(timeout: 5))
            let before = panel.frame
            field.tap()
            XCTAssertTrue(keyboard.waitForExistence(timeout: 5))
            func checkAnswer() {
                let visible = panel.frame.intersection(app.frame)
                let answer = field.frame
                XCTAssertLessThanOrEqual(visible.maxY, keyboard.frame.minY + 1, ui)
                XCTAssertGreaterThanOrEqual(answer.minY, visible.minY - 1, ui)
                XCTAssertLessThanOrEqual(answer.maxY, visible.maxY + 1, ui)
                XCTAssertTrue(field.isHittable)
            }
            capture(ui + " write-in after keyboard")
            XCTAssertLessThan(panel.frame.maxY, before.maxY)
            checkAnswer()
            let draft = "Use a custom layout with a wide image and a short summary for each story. Keep the author and date under the title."
            field.typeText(draft)
            XCTAssertEqual(field.value as? String, draft)
            capture(ui + " multiline answer")
            checkAnswer()
        }
    }

    func testInterviewPreviewAdvancesEveryPageAndKeepsDrafts() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchEnvironment["CRABIGATOR_TEST_QUESTIONS"] = "1"
        app.launch()
        XCTAssertTrue(app.staticTexts["Choose a layout"].waitForExistence(timeout: 10))
        capture("ASCII preview question")
        app.buttons["Prompt option 1"].tap()
        XCTAssertTrue(app.staticTexts["What happens at the end?"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.staticTexts["last-question-action"].label, "1,enter")
        let field = app.textViews["Your answer"]
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.tap(); field.typeText("Keep my draft")
        app.buttons["Refresh cursor"].tap()
        XCTAssertEqual(field.value as? String, "Keep my draft")
        capture("Second question keeps its draft")
        app.buttons["Prompt option 1"].tap()
        XCTAssertTrue(app.staticTexts["Start automatically?"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.staticTexts["last-question-action"].label, "1")
        capture("Third question")
        app.buttons["Prompt option 1"].tap()
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: app.buttons["Prompt option 1"])], timeout: 5), .completed)
    }
    func testInterviewPagingBackShowsSelectedAnswerAndSkips() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchEnvironment["CRABIGATOR_TEST_QUESTIONS"] = "1"
        app.launch()
        XCTAssertTrue(app.staticTexts["Choose a layout"].waitForExistence(timeout: 10))
        XCTAssertEqual(app.staticTexts["Prompt page counter"].label, "1 of 3")
        XCTAssertFalse(app.buttons["Prompt back"].isEnabled)
        // Answer Q1 with option 2 ("Cards") -> advances to Q2
        app.buttons["Prompt option 2"].tap()
        XCTAssertTrue(app.staticTexts["What happens at the end?"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.staticTexts["Prompt page counter"].label, "2 of 3")
        // Page back to Q1 -> option 2 is shown as Selected, and forward button becomes Next
        app.buttons["Prompt back"].tap()
        XCTAssertTrue(app.staticTexts["Choose a layout"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.buttons["Prompt option 2"].value as? String, "Selected")
        capture("Paged back with selected option")
        // Page forward to Q2, then skip Q2 to Q3
        app.buttons["Prompt next"].tap()
        XCTAssertTrue(app.staticTexts["What happens at the end?"].waitForExistence(timeout: 5))
        app.buttons["Prompt next"].tap()
        XCTAssertTrue(app.staticTexts["Start automatically?"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.staticTexts["Prompt page counter"].label, "3 of 3")
        capture("Skipped Q2 to Q3")
    }
    /// Drives a real live multi-question session on a paired physical device:
    /// answers Q1, pages back to verify the selected state, pages forward,
    /// skips Q2 to Q3, visits Review, backs out of Review, picks Q3, and submits.
    func testLiveQuestionPagingBackAndForth() throws {
        guard let id = ProcessInfo.processInfo.environment["CRABIGATOR_LIVE_QUESTION_SESSION"] else {
            throw XCTSkip("Requires a live session waiting on a 3-question prompt.")
        }
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launch()
        // Wait for either the session list/board or an already-open session
        XCTAssertTrue(app.buttons["Session " + id].waitForExistence(timeout: 25) || app.buttons["PRs"].waitForExistence(timeout: 5) || app.buttons["List"].waitForExistence(timeout: 5))
        let row = app.buttons["Session " + id]
        if !row.exists {
            if app.buttons["Back to list"].exists { app.buttons["Back to list"].tap() }
            if app.buttons["List"].exists { app.buttons["List"].tap() }
        }
        XCTAssertTrue(row.waitForExistence(timeout: 20), "Live session \(id) must appear on ClayPad")
        row.tap()

        let counter = app.staticTexts["Prompt page counter"]
        XCTAssertTrue(counter.waitForExistence(timeout: 25), "Live multi-question prompt must load")
        XCTAssertEqual(counter.label, "1 of 3")
        XCTAssertFalse(app.buttons["Prompt back"].isEnabled)
        capture("Live Q1 initial")

        // Answer Q1 with option 2 ("Thick")
        let opt2 = app.buttons["Prompt option 2"]
        XCTAssertTrue(opt2.waitForExistence(timeout: 10))
        opt2.tap()
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "label == '2 of 3'"), object: counter)], timeout: 15), .completed)
        capture("Live Q2 after answering Q1")

        // Page back to Q1 and verify option 2 is highlighted as Selected
        let back = app.buttons["Prompt back"]
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "isEnabled == true"), object: back)], timeout: 10), .completed)
        back.tap()
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "label == '1 of 3'"), object: counter)], timeout: 15), .completed)
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "value == 'Selected'"), object: opt2)], timeout: 10), .completed)
        capture("Live Q1 paged back with Thick selected")

        // Page forward to Q2 keeping Q1's answer, then skip Q2 to Q3, then advance to Review
        let next = app.buttons["Prompt next"]
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "isEnabled == true"), object: next)], timeout: 10), .completed)
        next.tap()
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "label == '2 of 3'"), object: counter)], timeout: 15), .completed)

        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "isEnabled == true"), object: next)], timeout: 10), .completed)
        next.tap()
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "label == '3 of 3'"), object: counter)], timeout: 15), .completed)
        capture("Live Q3 after skipping Q2")

        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "isEnabled == true"), object: next)], timeout: 10), .completed)
        next.tap()
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "label == 'Review'"), object: counter)], timeout: 15), .completed)
        capture("Live Review with Q2 and Q3 skipped")

        // Back from Review to Q3, pick option 3 ("Large"), then Submit answers on Review
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "isEnabled == true"), object: back)], timeout: 10), .completed)
        back.tap()
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "label == '3 of 3'"), object: counter)], timeout: 15), .completed)

        let opt3 = app.buttons["Prompt option 3"]
        XCTAssertTrue(opt3.waitForExistence(timeout: 10))
        opt3.tap()
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "label == 'Review'"), object: counter)], timeout: 15), .completed)
        capture("Live Review ready to submit")

        let submit = app.buttons["Prompt option 1"]
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "isEnabled == true"), object: submit)], timeout: 10), .completed)
        submit.tap()
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: counter)], timeout: 20), .completed)
        capture("Live prompt resolved")
    }
    private let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")

    func testPhoneSendAndRemoteResolution() throws {
        guard let id = ProcessInfo.processInfo.environment["CRABIGATOR_SEND_TEST_SESSION"] else {
            throw XCTSkip("Requires a dedicated live test session; sends a read-only question request.")
        }
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launch()
        XCTAssertTrue(app.buttons["PRs"].waitForExistence(timeout: 25) || app.buttons["Back to list"].exists)
        if app.buttons["Back to list"].exists { app.buttons["Back to list"].tap() }
        app.buttons["Search"].tap()
        let search = app.textFields["Search sessions"]
        search.tap(); search.typeText("notification test")
        let row = app.buttons["Session " + id]
        XCTAssertTrue(row.waitForExistence(timeout: 15)); row.tap()
        let field = app.textViews["Message"]
        XCTAssertTrue(field.waitForExistence(timeout: 15)); field.tap()
        field.typeText("Ask me one more question with AskUserQuestion: Is the phone keyboard working? Choices Yes and No. Do not inspect files or run commands.")
        let send = app.keyboards.buttons["Send"]
        XCTAssertTrue(send.exists)
        capture("Phone keyboard Send")
        send.tap()
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "value == ''"), object: field)], timeout: 10), .completed)
        let choice = app.buttons["Prompt option 1"]
        XCTAssertTrue(choice.waitForExistence(timeout: 60))
        capture("Waiting for laptop answer")
        // The test driver answers this dedicated session through tmux.
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: choice)], timeout: 30), .completed)
        capture("Question resolved in app")
    }

    func testOnlyTheGraphicShowsChoices() throws {
        let labels = (0..<16).map { "Pick \(UnicodeScalar(65 + $0)!)" }
        try expandFixture(question(labels))
        // The view's rows share these labels; menu buttons are the ones that are not rows.
        let shown = labels.filter { springboard.buttons.matching(NSPredicate(format: "label == %@ AND NOT (identifier BEGINSWITH 'Choice ')", $0)).firstMatch.exists }
        note("Action buttons shown: \(shown.count) of \(labels.count): \(shown.joined(separator: ", "))\n\n" + springboard.debugDescription)
        XCTAssertTrue(shown.isEmpty, "The expanded card must not repeat its choices as system actions")
        XCTAssertTrue(springboard.buttons["Choice Pick P"].exists, "The expanded view still lists every choice")
    }

    func testMultiSelectViewTicksBoxesWithoutAnswering() throws {
        try expandFixture(question(["Cheese", "Pepperoni", "Mushroom", "Olives"], multi: true))
        XCTAssertEqual(springboard.buttons.matching(NSPredicate(format: "label == 'Cheese'")).count, 1, "One tap would only tick a box, so only the row has this label")
        XCTAssertTrue(springboard.buttons["Open session"].exists, "The card keeps a way to open the session")
        springboard.buttons["Choice Cheese"].tap()
        springboard.buttons["Choice Olives"].tap()
        XCTAssertTrue(springboard.buttons["Submit choices"].exists)
        capture("Two boxes ticked")
    }

    /// Expands a real prompt notification and optionally answers it. With
    /// CRABIGATOR_TEST_NOTIFICATION_SESSION, the app posts that session's current
    /// prompt; otherwise the test waits for the next APNs banner with the title.
    func testLiveNotification() throws {
        let env = ProcessInfo.processInfo.environment
        guard let title = env["CRABIGATOR_LIVE_NOTIFICATION_TITLE"] else { throw XCTSkip("Requires a live session waiting on a question.") }
        continueAfterFailure = false
        if let session = env["CRABIGATOR_TEST_NOTIFICATION_SESSION"] { post(["CRABIGATOR_TEST_NOTIFICATION_SESSION": session]) }
        expand(springboard.descendants(matching: .any).matching(NSPredicate(format: "identifier == 'NotificationShortLookView' AND label CONTAINS %@", title)).firstMatch, wait: 120)
        note(springboard.debugDescription)
        if env["CRABIGATOR_TEST_EXPECT_RESOLVED"] == "1" {
            XCTAssertTrue(springboard.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'Choice '")).firstMatch.exists)
        }
        if let seconds = env["CRABIGATOR_TEST_PAUSE"].flatMap(Double.init) {
            // Time to change the prompt from the terminal, so the answer below is stale.
            Thread.sleep(forTimeInterval: seconds)
            capture("Before answering")
        }
        if let text = env["CRABIGATOR_TEST_REPLY"] {
            let field = springboard.textViews["Your answer"]
            XCTAssertTrue(field.waitForExistence(timeout: 5))
            field.tap()
            field.typeText(text)
            springboard.keyboards.buttons["Send"].tap()
            Thread.sleep(forTimeInterval: 3)
            capture("After replying")
        }
        if let label = env["CRABIGATOR_TEST_TAP_BUTTON"] {
            springboard.buttons[label].firstMatch.tap()
            Thread.sleep(forTimeInterval: 3)
            capture("After tapping \(label)")
        }
        for label in env["CRABIGATOR_TEST_TAP_CHOICE"]?.components(separatedBy: "|") ?? [] {
            // Choices separated by "|" answer one question after another in the same view.
            // "[Submit]" sends the boxes ticked on a multi-select question.
            if label == "[Submit]" {
                let submit = springboard.buttons["Submit choices"].firstMatch
                XCTAssertTrue(submit.waitForExistence(timeout: 10))
                submit.tap()
                Thread.sleep(forTimeInterval: 1)
                capture("After submitting choices")
                continue
            }
            let row = springboard.buttons["Choice " + label].firstMatch
            XCTAssertTrue(row.waitForExistence(timeout: 10), "\(label) must be a choice in the view")
            // Later questions are listed but disabled until the terminal reaches them.
            let enabled = XCTNSPredicateExpectation(predicate: NSPredicate(format: "isEnabled == true"), object: row)
            XCTAssertEqual(XCTWaiter.wait(for: [enabled], timeout: 15), .completed, "\(label) must become answerable")
            Thread.sleep(forTimeInterval: 1) // A tap while the view scrolls to the next question only stops the scroll.
            row.tap()
            Thread.sleep(forTimeInterval: 1)
            capture("After choosing \(label)")
        }
        if env["CRABIGATOR_TEST_SUBMIT"] == "1" {
            springboard.buttons["Submit choices"].tap()
            Thread.sleep(forTimeInterval: 1)
            capture("After submitting")
        }
        if env["CRABIGATOR_TEST_EXPECT_RESOLVED"] == "1" {
            let closed = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: springboard.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'Choice '")).firstMatch)
            XCTAssertEqual(XCTWaiter.wait(for: [closed], timeout: 15), .completed, "An answer from the laptop must close the card too")
            capture("Resolved from laptop")
        } else if env["CRABIGATOR_TEST_EXPECT_STALE"] == "1" {
            // The prompt changed after the view opened: nothing may be sent.
            let refused = springboard.staticTexts.matching(NSPredicate(format: "label IN %@", ["The question changed, so nothing was sent.", "This request was answered or has ended."])).firstMatch
            XCTAssertTrue(refused.waitForExistence(timeout: 10))
            capture("Stale answer refused")
        } else if env["CRABIGATOR_TEST_TAP_CHOICE"] != nil || env["CRABIGATOR_TEST_REPLY"] != nil {
            let closed = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: springboard.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'Choice '")).firstMatch)
            XCTAssertEqual(XCTWaiter.wait(for: [closed], timeout: 15), .completed, "The view closes once the prompt is done")
            capture("Closed")
        }
    }

    /// Tapping the question, not a choice, opens its session, even when the
    /// tap is what launches the app.
    func testTappingTheQuestionOpensItsSession() throws {
        let env = ProcessInfo.processInfo.environment
        guard let id = env["CRABIGATOR_TEST_NOTIFICATION_SESSION"], let title = env["CRABIGATOR_LIVE_NOTIFICATION_TITLE"] else {
            throw XCTSkip("Requires a live session waiting on a question.")
        }
        continueAfterFailure = false
        post(["CRABIGATOR_TEST_NOTIFICATION_SESSION": id])
        expand(springboard.descendants(matching: .any).matching(NSPredicate(format: "identifier == 'NotificationShortLookView' AND label CONTAINS %@", title)).firstMatch, wait: 30)
        let question = springboard.descendants(matching: .any)["Open question 1"].firstMatch
        XCTAssertTrue(question.waitForExistence(timeout: 10))
        // Close the app under the open card, so the tap has to launch it.
        let app = XCUIApplication()
        app.terminate()
        question.tap()
        XCTAssertTrue(app.wait(for: .runningForeground, timeout: 15))
        XCTAssertTrue(app.descendants(matching: .any)["Selected session " + id].firstMatch.waitForExistence(timeout: 30), "The app must open the notification's session")
        capture("Opened from the question")
    }

    private func question(_ labels: [String], multi: Bool = false) -> [String: Any] {
        ["id": "fixture-\(UUID().uuidString)", "title": "Notification check", "state": "question", "prompt_revision": 1,
         "prompt": ["prompt_type": "question", "current_question": 0,
                    "questions": [["question": "Which one?", "header": "Pick", "options": labels.map { ["label": $0] }, "multi_select": multi, "allows_other": false]]]]
    }
    private func expandFixture(_ snapshot: [String: Any]) throws {
        guard ProcessInfo.processInfo.environment["CRABIGATOR_NOTIFICATION_UI_TESTS"] == "1" else {
            throw XCTSkip("Requires a device with notifications allowed for Crabigator.")
        }
        continueAfterFailure = false
        post(["CRABIGATOR_TEST_NOTIFICATION": String(decoding: try JSONSerialization.data(withJSONObject: snapshot), as: UTF8.self)])
        expand(springboard.descendants(matching: .any).matching(identifier: "NotificationShortLookView").firstMatch, wait: 15)
    }
    /// The app posts the notification a few seconds after launch; leave it so a banner shows.
    private func post(_ environment: [String: String]) {
        let app = XCUIApplication()
        app.launchEnvironment = environment
        app.launch()
        Thread.sleep(forTimeInterval: 1)
        #if !targetEnvironment(macCatalyst)
        XCUIDevice.shared.press(.home)
        #endif
    }
    private func expand(_ banner: XCUIElement, wait: TimeInterval) {
        XCTAssertTrue(banner.waitForExistence(timeout: wait))
        Thread.sleep(forTimeInterval: 0.8)
        capture("Banner")
        banner.press(forDuration: 1.2)
        Thread.sleep(forTimeInterval: 1.5)
        capture("Expanded")
    }
    private func note(_ text: String) {
        let attachment = XCTAttachment(string: text)
        attachment.name = "Findings"; attachment.lifetime = .keepAlways; add(attachment)
    }
    private func capture(_ name: String) {
        let attachment = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        attachment.name = name; attachment.lifetime = .keepAlways; add(attachment)
    }
}
