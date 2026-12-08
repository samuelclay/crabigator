import XCTest

final class DemoTests: XCTestCase {
    func testThreeModeSampleChoiceAndMessage() {
        let app = XCUIApplication()
        app.launchEnvironment["CRABIGATOR_TEST_DEMO"] = "1"
        app.launch()
        XCTAssertTrue(app.staticTexts["Crabigator demo"].waitForExistence(timeout: 10))
        capture("demo-topline", app)
        app.buttons["Demo mode List"].tap()
        XCTAssertTrue(app.buttons["Demo list sample-retry"].waitForExistence(timeout: 5))
        capture("demo-list", app)
        app.buttons["Demo mode PRs"].tap()
        XCTAssertTrue(app.buttons["Demo pr sample-retry"].waitForExistence(timeout: 5))
        capture("demo-pr-board", app)
        app.buttons["Demo pr sample-retry"].tap()
        let firstOption = app.buttons["Prompt option 1"]
        XCTAssertTrue(firstOption.waitForExistence(timeout: 5))
        capture("demo-question", app)
        let input = app.descendants(matching: .any)["demo-message"]
        input.tap()
        if app.buttons["demo-hide-keyboard"].waitForExistence(timeout: 2) {
            app.buttons["demo-hide-keyboard"].tap()
        }
        XCTAssertTrue(firstOption.waitForExistence(timeout: 5))
        firstOption.tap()
        XCTAssertFalse(firstOption.waitForExistence(timeout: 2))
        XCTAssertTrue(input.waitForExistence(timeout: 5))
        input.tap()
        input.typeText("Show the tests")
        XCTAssertTrue(app.buttons["Send"].isHittable)
        capture("demo-keyboard", app)
        app.buttons["Send"].tap()
        let reply = XCTNSPredicateExpectation(predicate: NSPredicate(format: "value CONTAINS %@", "your message stayed on this device"), object: app.textViews["terminal-output"])
        XCTAssertEqual(XCTWaiter.wait(for: [reply], timeout: 5), .completed)
        capture("demo-reply", app)
        let previous = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Previous prompt")).firstMatch
        XCTAssertTrue(previous.label.contains("3 of 3, Show the tests"))
        let bottom = app.buttons["Scroll to bottom"]
        XCTAssertFalse(bottom.exists)
        previous.tap()
        XCTAssertTrue(bottom.isHittable)
        XCTAssertTrue(previous.label.contains("2 of 3, Exponential backoff"))
        previous.tap()
        let next = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Next prompt")).firstMatch
        XCTAssertTrue(next.label.contains("3 of 3, Show the tests"))
        next.tap()
        XCTAssertFalse(next.exists)
        bottom.tap()
        XCTAssertFalse(bottom.exists)
        XCTAssertTrue(app.buttons["demo-reset"].exists)
        app.buttons["demo-reset"].tap()
        XCTAssertTrue(app.buttons["Prompt option 1"].waitForExistence(timeout: 5))
    }

    private func capture(_ name: String, _ app: XCUIApplication) {
        let attachment = XCTAttachment(screenshot: app.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }
}
