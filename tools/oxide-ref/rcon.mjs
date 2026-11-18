// Web RCON one-shot: node rcon.mjs <port> <password> <command>... ; prints each reply's Message, exits after
// the last reply (or 10 s). Commands run in order, one at a time.
const [port, password, ...commands] = process.argv.slice(2);
const ws = new WebSocket(`ws://127.0.0.1:${port}/${password}`);
const timer = setTimeout(() => { console.error("rcon: timeout"); process.exit(2); }, 10000 + 2000 * commands.length);
let next = 0;
const send = () => ws.send(JSON.stringify({ Identifier: 1000 + next, Message: commands[next], Name: "WebRcon" }));
ws.onopen = () => (commands.length ? send() : process.exit(0));
ws.onerror = (e) => { console.error(`rcon: ${e.message ?? "connection failed"}`); process.exit(1); };
ws.onmessage = (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.Identifier !== 1000 + next) return;
  console.log(`> ${commands[next]}\n${msg.Message}`);
  if (++next < commands.length) send();
  else { clearTimeout(timer); ws.close(); process.exit(0); }
};
