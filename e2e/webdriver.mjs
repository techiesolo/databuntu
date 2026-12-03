const ELEMENT = "element-6066-11e4-a52e-4f735466cecf"

export const keys = { ctrl: "", shift: "", enter: "" }
export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

export async function openSession(base, application) {
  const request = async (method, path, body) => {
    const response = await fetch(base + path, {
      method,
      headers: { "content-type": "application/json" },
      body: body ? JSON.stringify(body) : undefined,
    })
    const json = await response.json()
    if (json.value?.error) throw new Error(`${method} ${path}: ${json.value.error} ${json.value.message}`)
    return json.value
  }
  const { sessionId } = await request("POST", "/session", {
    capabilities: { alwaysMatch: { "tauri:options": { application } } },
  })
  const at = (path) => `/session/${sessionId}${path}`
  const keyActions = (values) => [{ type: "key", id: "keyboard", actions: values }]
  const press = (value) => [
    { type: "keyDown", value },
    { type: "keyUp", value },
  ]

  const session = {
    exec: (script) => request("POST", at("/execute/sync"), { script, args: [] }),
    find: async (xpath) => (await request("POST", at("/element"), { using: "xpath", value: xpath }))[ELEMENT],
    click: (element) => request("POST", at(`/element/${element}/click`), {}),
    type: (element, text) => request("POST", at(`/element/${element}/value`), { text }),
    keys: (text) => request("POST", at("/actions"), { actions: keyActions([...text].flatMap(press)) }),
    chord: (modifiers, key) =>
      request("POST", at("/actions"), {
        actions: keyActions([
          ...modifiers.map((value) => ({ type: "keyDown", value })),
          ...press(key),
          ...[...modifiers].reverse().map((value) => ({ type: "keyUp", value })),
        ]),
      }),
    doubleClick: async (element) => {
      const rect = await request("GET", at(`/element/${element}/rect`))
      const x = Math.round(rect.x + 30)
      const y = Math.round(rect.y + rect.height / 2)
      const click = [
        { type: "pointerDown", button: 0 },
        { type: "pointerUp", button: 0 },
      ]
      await request("POST", at("/actions"), {
        actions: [
          {
            type: "pointer",
            id: "mouse",
            parameters: { pointerType: "mouse" },
            actions: [{ type: "pointerMove", x, y }, ...click, ...click],
          },
        ],
      })
    },
    screenshot: async (path) => {
      const { writeFile } = await import("node:fs/promises")
      await writeFile(path, Buffer.from(await request("GET", at("/screenshot")), "base64"))
    },
    close: () => request("DELETE", at("")).catch(() => {}),
  }
  session.waitFor = async (xpath, timeoutMs = 20000) => {
    const deadline = Date.now() + timeoutMs
    for (;;) {
      try {
        return await session.find(xpath)
      } catch (error) {
        if (Date.now() > deadline) throw error
        await sleep(200)
      }
    }
  }
  return session
}
