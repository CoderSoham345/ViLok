"""Run against a built, locally served calculator; never use a personal browser profile."""
import os
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

url = "http://127.0.0.1:" + str(int(os.environ.get("PORT", "4175")))
with sync_playwright() as playwright:
    browser = playwright.chromium.launch(channel="chrome", headless=True)
    page = browser.new_page(viewport={"width": 720, "height": 700})
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.route("**/*", lambda route: route.continue_()
               if urlsplit(route.request.url).netloc == urlsplit(url).netloc else route.abort())
    page.goto(url)
    expect(page.get_by_text("Interactive preview ready")).to_be_visible()
    first = page.get_by_role("textbox", name="First number")
    second = page.get_by_role("textbox", name="Second number")
    add = page.get_by_role("button", name="Add")
    subtract = page.get_by_role("button", name="Subtract")
    result = page.get_by_role("status", name="Result")
    first.fill("0.1")
    second.fill("0.2")
    second.press("Tab")
    expect(add).to_be_focused()
    add.press("Enter")
    expect(result).to_have_text("0.3")
    subtract.click()
    expect(result).to_have_text("-0.1")
    first.fill("oops")
    add.click()
    expect(first).to_have_attribute("aria-invalid", "true")
    expect(page.get_by_role("alert")).to_have_text("First number: enter a number.")
    expect(result).to_have_text("-0.1")
    first.fill("1.2")
    add.click()
    expect(result).to_have_text("1.4")
    expect(page.get_by_role("alert")).to_be_empty()
    page.set_viewport_size({"width": 260, "height": 700})
    page.wait_for_function("""() => document.querySelector('#gui-2').getBoundingClientRect().top
                             > document.querySelector('#gui-1').getBoundingClientRect().bottom""")
    page.get_by_role("link", name="Greeter").click()
    expect(page.get_by_role("heading", name="Greeter")).to_be_visible()
    name = page.get_by_role("textbox", name="Name")
    literal = "<b>Rima</b>"
    name.fill(literal)
    page.get_by_role("button", name="Say hello").click()
    expect(page.get_by_role("status", name="Greeting")).to_have_text("Hello, " + literal)
    expect(page.locator("output b")).to_have_count(0)
    assert not errors, errors
    print("Passed: calculator startup, named inputs, tab/Enter, exact add/subtract,"
          " invalid input, recovery, narrow layout and greeter text binding.")
    browser.close()
