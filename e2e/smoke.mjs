import { keys, openSession, sleep } from "./webdriver.mjs"

const [application] = process.argv.slice(2)
const driver = process.env.DATABUNTU_E2E_DRIVER ?? "http://127.0.0.1:4444"
const uri =
  process.env.DATABUNTU_E2E_PG_URL ??
  "postgres://databuntu:databuntu@127.0.0.1:54317/databuntu?sslmode=disable"
const treeItem = (name) => `//*[@role='treeitem'][.//span[normalize-space()='${name}']]`

const steps = []
const step = async (name, action) => {
  const started = Date.now()
  await action()
  steps.push(`ok   ${name} (${Date.now() - started} ms)`)
}

const app = await openSession(driver, application)
let failed = false
try {
  await step("create a connection from a URI", async () => {
    await app.click(await app.waitFor("//button[contains(.,'New connection')]"))
    await app.type(await app.waitFor("//input[@aria-label='Connection URI']"), uri)
    await app.click(await app.find("//button[normalize-space()='Apply URI']"))
    await app.click(await app.find("//button[normalize-space()='Test']"))
    await app.waitFor("//*[@role='status'][contains(.,'Connected')]")
    await app.click(await app.find("//button[normalize-space()='Save']"))
  })
  await step("connect and browse databases", async () => {
    const root = await app.waitFor("//*[@role='treeitem'][@data-kind='connection']")
    await app.doubleClick(root)
    await app.waitFor(`${treeItem("postgres")}[@data-kind='database']`)
    await app.click(root)
  })
  await step("run a query in a new console", async () => {
    await app.chord([keys.ctrl, keys.shift], "n")
    await app.click(await app.waitFor("//*[contains(@class,'cm-content')]"))
    await app.keys("select 41 + 1 as answer")
    await app.chord([keys.ctrl], keys.enter)
    await app.waitFor("//*[@data-testid='statement-log'][contains(.,'1 row')]")
    const status = await app.exec("return document.querySelector('[data-testid=run-status]').textContent")
    if (!status.startsWith("ok")) throw new Error(`unexpected run status: ${status}`)
    if (process.env.DATABUNTU_E2E_SCREENSHOT) await app.screenshot(process.env.DATABUNTU_E2E_SCREENSHOT)
  })
  await step("zoom the interface and reset it", async () => {
    const rootSize = () => app.exec("return getComputedStyle(document.documentElement).fontSize")
    await app.chord([keys.ctrl], "=")
    if ((await rootSize()) !== "20px") throw new Error(`zoom in gave ${await rootSize()}`)
    await app.waitFor("//button[normalize-space()='111%']")
    await app.chord([keys.ctrl], "0")
    if ((await rootSize()) !== "18px") throw new Error(`reset gave ${await rootSize()}`)
  })
} catch (error) {
  failed = true
  steps.push(`FAIL ${error instanceof Error ? error.message : String(error)}`)
  await sleep(100)
} finally {
  await app.close()
}

console.log(steps.join("\n"))
process.exit(failed ? 1 : 0)
