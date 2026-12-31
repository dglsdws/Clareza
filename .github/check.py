"""Checks a packed Clareza, on the computers of GitHub Actions.

    check.py <command line> <window>

It uses the command line, opens the window with a model and asks, as an AI
program would, whether the model is there. On macOS, <window> is the `.app`: the
file arrives in another way, and it has failed in other programs only now and
then, so it is opened many times.

It turns on the connection with AIs in the settings of whoever runs it: it stops
if there already are settings.
"""

import base64
import json
import os
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

MAC = sys.platform == "darwin"
WINDOWS = sys.platform == "win32"
PATIENCE = 90
REPEAT = 10

MODEL = """ISO-10303-21;
HEADER;
FILE_DESCRIPTION((''),'2;1');
FILE_NAME('','',(''),(''),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCPROJECT('0000000000000000000001',$,'Check',$,$,$,$,(#6),#7);
#2=IFCCARTESIANPOINT((0.,0.,0.));
#3=IFCAXIS2PLACEMENT3D(#2,$,$);
#4=IFCLOCALPLACEMENT($,#3);
#6=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#3,$);
#7=IFCUNITASSIGNMENT((#8));
#8=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#10=IFCBUILDINGSTOREY('0000000000000000000010',$,'Storey',$,$,#4,$,$,.ELEMENT.,0.);
#11=IFCRELAGGREGATES('0000000000000000000011',$,$,$,#1,(#10));
#20=IFCBLOCK(#3,4.,0.2,3.);
#21=IFCSHAPEREPRESENTATION(#6,'Body','CSG',(#20));
#22=IFCPRODUCTDEFINITIONSHAPE($,$,(#21));
#23=IFCWALL('0000000000000000000023',$,'Wall',$,$,#4,#22,$,.SOLIDWALL.);
#24=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000024',$,$,$,(#23),#10);
ENDSEC;
END-ISO-10303-21;
"""


def settings():
    home = Path.home()
    if WINDOWS:
        return Path(os.environ["APPDATA"], "clareza", "data", "app.ron")
    if MAC:
        return home / "Library/Application Support/clareza/app.ron"
    data = os.environ.get("XDG_DATA_HOME")
    return (Path(data) if data else home / ".local/share") / "clareza/app.ron"


def run(command, **more):
    done = subprocess.run(
        command, capture_output=True, text=True, encoding="utf-8", timeout=120, **more
    )
    if done.returncode != 0:
        raise SystemExit(f"{command}: {done.returncode}\n{done.stdout}{done.stderr}")
    return done.stdout


class Clareza:
    def __init__(self, line, window):
        self.line, self.window, self.process = line, window, None

    def ask(self, tool, **arguments):
        """What the open window answers; `None`: it is not open."""
        start = {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "check", "version": "1"},
        }
        call = {"name": tool, "arguments": arguments}
        lines = [
            {"id": 1, "method": "initialize", "params": start},
            {"method": "notifications/initialized"},
            {"id": 2, "method": "tools/call", "params": call},
        ]
        text = "".join(json.dumps({"jsonrpc": "2.0"} | m) + "\n" for m in lines)
        answers = [json.loads(m) for m in run([self.line, "mcp"], input=text).splitlines()]
        result = next(a["result"] for a in answers if a.get("id") == 2)
        return None if result.get("isError") else result["content"]

    def open(self, model):
        if MAC:
            run(["open", "-a", self.window, str(model)])
        elif self.process is None:
            command = [self.window, str(model)]
            self.process = subprocess.Popen(command, start_new_session=True)

    def wait_for(self, model):
        start = time.monotonic()
        while time.monotonic() - start < PATIENCE:
            if self.process and self.process.poll() is not None:
                raise SystemExit(f"the window closed: {self.process.returncode}")
            answer = self.ask("state")
            if answer and model.stem in json.dumps(answer):
                return time.monotonic() - start
            time.sleep(0.5)
        raise SystemExit(f"{model.name} did not open. Last answer: {answer}")

    def close(self):
        if MAC:
            subprocess.run(["pkill", "-x", "clareza-app"], check=False)
            time.sleep(2)
        elif self.process:
            if WINDOWS:
                self.process.kill()
            else:
                # An AppImage may start the window as another process.
                os.killpg(self.process.pid, signal.SIGKILL)
            self.process.wait()
            self.process = None

    def picture(self, to):
        for part in self.ask("screenshot") or []:
            if part["type"] == "image":
                Path(to).write_bytes(base64.b64decode(part["data"]))
                return
        raise SystemExit("no picture of the 3D")


def mac_only(clareza, folder):
    """The file arrives with Clareza closed and with it already open."""
    for turn in range(REPEAT):
        clareza.close()
        for when in ("closed", "open"):
            model = folder / f"{when}-{turn}.ifc"
            model.write_text(MODEL)
            clareza.open(model)
            print(f"{model.name}: {clareza.wait_for(model):.1f} s", flush=True)

    # With the window hidden, macOS may slow the program down after a while.
    script = 'tell application "System Events" to set visible of process "clareza-app" to false'
    hidden = subprocess.run(["osascript", "-e", script], capture_output=True, text=True)
    print("window hidden:", hidden.returncode == 0, hidden.stderr.strip())
    time.sleep(60)
    start = time.monotonic()
    if clareza.ask("state") is None:
        raise SystemExit("no answer with the window hidden")
    print(f"answer with the window hidden: {time.monotonic() - start:.1f} s", flush=True)


def main():
    line, window = sys.argv[1:]
    place = settings()
    if place.exists():
        raise SystemExit(f"there already are settings: {place}")
    place.parent.mkdir(parents=True, exist_ok=True)
    prefs = json.dumps({"ai": {"enabled": True}})
    place.write_text(json.dumps({"clareza-prefs": prefs}), encoding="utf-8")

    folder = Path(tempfile.mkdtemp())
    model = folder / "first.ifc"
    model.write_text(MODEL)
    print(run([line, "--version"]).strip())
    run([line, "info", str(model)])

    clareza = Clareza(line, window)
    try:
        clareza.open(model)
        print(f"{model.name}: {clareza.wait_for(model):.1f} s", flush=True)
        clareza.picture("window.png")
        if MAC:
            mac_only(clareza, folder)
    finally:
        clareza.close()


main()
