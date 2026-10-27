// RPC surface. trace.py concatenates agent/*.js in AGENT_ORDER into one Frida script.
'use strict';

let refused = null;
let started = false;

// Hooks the icall resolver as soon as GameAssembly.dll is mapped, before most icalls resolve.
function startWhenLoaded() {
    const go = () => {
        if (started) return;
        started = true;
        bindApi();
        hookResolver();
        installPending();
        setInterval(installPending, 200);
        send({ type: 'started', resolver: where(resolverFn()) });
    };
    if (gameAssembly() !== null) return go();
    Process.attachModuleObserver({
        onAdded(m) { if (m.name.toLowerCase() === 'gameassembly.dll') go(); },
    });
}

rpc.exports = {
    init(c) {
        cfg = c;
        const eac = Process.enumerateModules().map(m => m.name).filter(n => /anticheat/i.test(n));
        if (eac.length > 0) {
            refused = eac;
            return { refused: eac };
        }
        toResolve = c.candidates || [];
        stateCfg = c.state || null;
        mainThreadId();
        startWhenLoaded();
        return { refused: null, main_thread: mainTid, exe: Process.mainModule.path };
    },
    snapshot,
    dump(scene) {
        return requestDump(scene);
    },
};
