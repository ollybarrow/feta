"""Build station interactions exercised by stations_browser.py."""

from browser import wait


def desktop_palette(page):
    get = page.locator
    panel = get("#partsPanel")
    assert panel.is_visible()
    # Hover at the centre of this real assembly. The callout identifies
    # the visible cap without writing a picked point to the part.
    get("#viewport").hover()
    wait(page, "!$('partTag').hidden && !dirty")
    assert get("#partTag b").text_content() == "dust-cap"
    assert " mm" in get("#partTag small").text_content()
    assert page.evaluate("!hoverPart.pin && !selected && editor.hidden")
    get("#toggleParts").click()
    assert not get("#partTag").is_visible()
    assert not panel.is_visible()
    get("#toggleParts").click()
    search = get("#partFilter")
    search.fill("screw")
    assert get("#partList button:visible").count() == 3
    search.fill("lid")
    lid = get('#partList button[title="lid"]')
    assert lid.is_visible() and get("#partList button:visible").count() == 1
    tile = lid.locator("canvas")
    assert tile.is_visible()
    wait(page, """(()=>{
      const c=document.querySelector('#partList button[title="lid"] canvas');
      const pixels=c.getContext('2d').getImageData(0,0,c.width,c.height).data;
      return pixels.some((v,i)=>i%4===3 && v>0);
    })()""")
    original = tile.evaluate("c=>c.toDataURL()")
    before = page.evaluate("source")
    lid.press("Enter")
    assert get("#editor").is_visible() and get("#partName").input_value() == "lid"

    orange = get('#finishes button[title="Orange"]')
    orange.click()
    assert page.evaluate("pending==='#F06939'")
    get('#finishes button[title="Blue"]').click()
    assert page.evaluate("pending==='#2372E8'") and get("#saveScene").is_disabled()
    assert page.evaluate("source") == before
    page.keyboard.press("Escape")
    wait(page, "!pending && editor.hidden && !dirty")
    assert tile.evaluate("c=>c.toDataURL()") == original

    lid.click()
    orange.click()
    get("#try").click()
    wait(page, "!dirty")
    assert page.evaluate("!pending && originals.get('lid').color==='#F06939'")
    assert tile.evaluate("c=>c.toDataURL()") != original
    get("#back").click()
    get("#dismiss").click()
    wait(page, "!dirty")
    assert page.evaluate("source") == before
    assert tile.evaluate("c=>c.toDataURL()") == original
    search.fill("")
    assert get("#partList button:visible").count() == len(before["parts"])
    get('#compass [title="Top view"]').click()
    wait(page, "pitch===Math.PI/2 && !dirty")
    get("#zoomIn").click()
    assert page.evaluate("zoom>1")
    get("#fit").click()
    assert page.evaluate("zoom===1 && pitch===Math.PI/2")
    get("#homeView").click()
    wait(page, "zoom===1 && !dirty")


def mobile_palette(page):
    get = page.locator
    assert not get("#partsPanel").is_visible()
    get("#toggleParts").tap()
    assert get("#partsPanel").is_visible()
    get('#partList button[title="board"]').tap()
    wait(page, "!editor.hidden && !dirty")
    assert not get("#partsPanel").is_visible()
    assert get("#partName").input_value() == "board"
    box = get("#editor").bounding_box()
    assert 0 <= box["x"] and box["x"] + box["width"] <= 320
    get("#dismiss").tap()
