const assert = require('node:assert/strict');
const expected = ['initialize', 'launch', 'setBreakpoints', 'configurationDone', 'stackTrace', 'scopes', 'variables'];
let incoming = Buffer.alloc(0);
function send(obj) {
  const body = JSON.stringify(obj);
  process.stdout.write('Content-Length: ' + Buffer.byteLength(body) + '\r\n\r\n' + body);
}
process.stdin.on('data', bytes => {
  incoming = Buffer.concat([incoming, bytes]);
  while (true) {
    const end = incoming.indexOf('\r\n\r\n');
    if (end < 0) return;
    const size = Number(incoming.toString('ascii', 0, end).split(':')[1]);
    if (incoming.length < end + 4 + size) return;
    const req = JSON.parse(incoming.toString('utf8', end + 4, end + 4 + size));
    incoming = incoming.subarray(end + 4 + size);
    if (req.command === 'disconnect') process.exit(0);
    assert.equal(req.command, expected.shift());
    const a = req.arguments;
    if (req.command === 'launch') assert.equal(a.program, 'example.py');
    if (req.command === 'setBreakpoints') assert.equal(a.breakpoints[0].line, 8);
    if (req.command === 'stackTrace') assert.equal(a.threadId, 73);
    if (req.command === 'scopes') assert.equal(a.frameId, 42);
    if (req.command === 'variables') assert.equal(a.variablesReference, 95);
    send({type:'response',request_seq:req.seq,command:req.command,success:true,body:{supportsConfigurationDoneRequest:true}});
    if (req.command === 'launch') send({type:'event',event:'initialized'});
    if (req.command === 'configurationDone') send({type:'event',event:'stopped',body:{threadId:73,reason:'breakpoint'}});
  }
});
