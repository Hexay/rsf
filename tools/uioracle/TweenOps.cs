using System.Text.Json;
using UnityEngine;

namespace UiOracle;

/// A `tween` scenario's ops and descr setters. A handle `h` names a started tween, modulo how many there are; with none the op is skipped.
internal sealed partial class TweenKind
{
    static Vector3 V(float[] a, int at = 0) => new(a[at], a[at + 1], a[at + 2]);

    static Color C(float[] a, int at = 0) => new(a[at], a[at + 1], a[at + 2], a[at + 3]);

    void Do(JsonElement op)
    {
        string name = op.GetProperty("op").GetString()!;
        bool Flag() => op.GetProperty("c").GetBoolean();
        int handle = -1;
        if (op.TryGetProperty("h", out var h))
        {
            if (_started.Count == 0) return;
            handle = h.GetInt32() % _started.Count;
        }
        switch (name)
        {
            case "start":
                var d = Start(op);
                _started.Add(d);
                _ids.Add(d.id);
                foreach (var s in op.GetProperty("set").EnumerateArray()) Set(d, s);
                break;
            case "set":
                foreach (var s in op.GetProperty("set").EnumerateArray()) Set(_started[handle], s);
                break;
            case "cancel": LeanTween.cancel(_ids[handle], Flag()); break;
            case "cancelNode": LeanTween.cancel(_nodes[op.GetProperty("n").GetInt32()], Flag()); break;
            case "cancelAll": LeanTween.cancelAll(Flag()); break;
            case "pause": LeanTween.pause(_ids[handle]); break;
            case "resume": LeanTween.resume(_ids[handle]); break;
            case "pauseAll": LeanTween.pauseAll(); break;
            case "resumeAll": LeanTween.resumeAll(); break;
            case "update": LeanTween.update(); break;
            case "manual": LeanTween.dtManual = Floats.Decode(op.GetProperty("v")); break;
            case "tweening": _trace.Add("q" + (LeanTween.isTweening(_ids[handle]) ? 1 : 0)); break;
            case "descr": _trace.Add("D" + (LeanTween.descr(_ids[handle]) is { } found ? (found.uniqueId & 0xFFFF).ToString() : "-")); break;
            case "running": _trace.Add("R" + LeanTween.tweensRunning); break;
            default: throw new ArgumentException("no tween op " + name);
        }
    }

    LTDescr Start(JsonElement op)
    {
        var go = _nodes[op.GetProperty("n").GetInt32()];
        var rt = (RectTransform)go.transform;
        float[] a = A(op.GetProperty("a"));
        float t = Floats.Decode(op.GetProperty("t"));
        return op.GetProperty("k").GetString() switch
        {
            "value" => LeanTween.value(go, a[0], a[1], t),
            "value3" => LeanTween.value(go, V(a), V(a, 3), t),
            "valueColor" => LeanTween.value(go, C(a), C(a, 4), t),
            "color" => LeanTween.color(go, C(a), t),
            "alpha" => LeanTween.alphaCanvas(go.GetComponent<CanvasGroup>(), a[0], t),
            "scale" => LeanTween.scale(go, V(a), t),
            "scaleX" => LeanTween.scaleX(go, a[0], t),
            "scaleY" => LeanTween.scaleY(go, a[0], t),
            "scaleZ" => LeanTween.scaleZ(go, a[0], t),
            "moveLocal" => LeanTween.moveLocal(go, V(a), t),
            "moveLocalX" => LeanTween.moveLocalX(go, a[0], t),
            "moveLocalY" => LeanTween.moveLocalY(go, a[0], t),
            "moveLocalZ" => LeanTween.moveLocalZ(go, a[0], t),
            "move" => LeanTween.move(rt, V(a), t),
            "moveX" => LeanTween.moveX(rt, a[0], t),
            "moveY" => LeanTween.moveY(rt, a[0], t),
            "moveZ" => LeanTween.moveZ(rt, a[0], t),
            "canvasScale" => LeanTween.scale(rt, V(a), t),
            "size" => LeanTween.size(rt, new Vector2(a[0], a[1]), t),
            "delayed" => LeanTween.delayedCall(go, t, Cb(op.GetProperty("cb").GetInt32())),
            var k => throw new ArgumentException("no tween start " + k),
        };
    }

    void Set(LTDescr d, JsonElement s)
    {
        float F() => Floats.Decode(s[1]);
        int I() => s[1].GetInt32();
        bool B() => s[1].GetBoolean();
        object? P() => s.GetArrayLength() > 2 ? s[2].GetInt32() : null;
        switch (s[0].GetString())
        {
            case "ease": d.setEase((LeanTweenType)I()); break;
            case "curve": d.setEase(new AnimationCurve([.. s[1].EnumerateArray().Select(k => A(k)).Select(k => new Keyframe(k[0], k[1], k[2], k[3]))])); break;
            case "delay": d.setDelay(F()); break;
            case "overshoot": d.setOvershoot(F()); break;
            case "period": d.setPeriod(F()); break;
            case "from": d.setFrom(V(A(s[1]))); break;
            case "fromF": d.setFrom(F()); break;
            case "to": d.setTo(V(A(s[1]))); break;
            case "diff": d.setDiff(V(A(s[1]))); break;
            case "passed": d.setPassed(F()); break;
            case "time": d.setTime(F()); break;
            case "speed": d.setSpeed(F()); break;
            case "repeat": d.setRepeat(I()); break;
            case "loopType": d.setLoopType((LeanTweenType)I()); break;
            case "loopCount": d.setLoopCount(I()); break;
            case "loopOnce": d.setLoopOnce(); break;
            case "loopClamp": d.setLoopClamp(); break;
            case "loopClampN": d.setLoopClamp(I()); break;
            case "loopPingPong": d.setLoopPingPong(); break;
            case "loopPingPongN": d.setLoopPingPong(I()); break;
            case "ignoreTimeScale": d.setIgnoreTimeScale(B()); break;
            case "estimated": d.setUseEstimatedTime(B()); break;
            case "frames": d.setUseFrames(B()); break;
            case "manual": d.setUseManualTime(B()); break;
            case "onCompleteOnRepeat": d.setOnCompleteOnRepeat(B()); break;
            case "onCompleteOnStart": d.setOnCompleteOnStart(B()); break;
            case "hasInitialized": d.setHasInitialized(B()); break;
            case "point": d.setPoint(V(A(s[1]))); break;
            case "axis": d.setAxis(V(A(s[1]))); break;
            case "direction": d.setDirection(F()); break;
            case "fromColor": d.setFromColor(C(A(s[1]))); break;
            case "pause": d.pause(); break;
            case "resume": d.resume(); break;
            case "onUpdate": d.setOnUpdate(CbFloat(I())); break;
            case "onUpdateRatio": d.setOnUpdateRatio(CbRatio(I())); break;
            case "onUpdateObject": d.setOnUpdate(CbFloatObject(I()), P()); break;
            case "onUpdateVector2": d.setOnUpdate(CbVector2(I()), P()); break;
            case "onUpdateVector3": d.setOnUpdate(CbVector3(I()), P()); break;
            case "onUpdateVector3Object": d.setOnUpdate(CbVector3Object(I()), P()); break;
            case "onUpdateColor": d.setOnUpdateColor(CbColor(I())); break;
            case "onUpdateColorObject": d.setOnUpdateColor(CbColorObject(I())); break;
            case "onUpdateParam": d.setOnUpdateParam(s[1].ValueKind == JsonValueKind.Null ? null : I()); break;
            case "onComplete": d.setOnComplete(Cb(I())); break;
            case "onCompleteObject": d.setOnComplete(CbObject(I()), P()); break;
            case "onCompleteParam": d.setOnCompleteParam(s[1].ValueKind == JsonValueKind.Null ? null : I()); break;
            case "onStart": d.setOnStart(Cb(I())); break;
            case "none": break;
            case var name: throw new ArgumentException("no descr setter " + name);
        }
    }
}
