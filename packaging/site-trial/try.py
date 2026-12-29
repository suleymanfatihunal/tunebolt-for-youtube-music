# YouTube sayfasını tutan pencereyi (--site-player) gerçek WebView2 ile, taklit bir sayfada dener. Yalnızca Windows.
# Kullanım: python try.py <hata ayıklama derlemesi tunebolt.exe>
import ctypes, ctypes.wintypes as wt, json, os, queue, subprocess, sys, tempfile, threading, time

here = os.path.dirname(os.path.abspath(__file__))
data = tempfile.mkdtemp()
page = subprocess.Popen([sys.executable, os.path.join(here, "page.py"), "8110"], stderr=subprocess.PIPE, text=True)
seen = queue.Queue()
threading.Thread(target=lambda: [seen.put(line.strip()) for line in page.stderr], daemon=True).start()
env = {**os.environ, "TUNEBOLT_SITE": "http://127.0.0.1:8110", "TUNEBOLT_DATA": data}
app = subprocess.Popen([sys.argv[1], "--site-player"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf8", env=env)
words = queue.Queue()
threading.Thread(target=lambda: [words.put((time.time(), json.loads(line))) for line in app.stdout if line.startswith(("{", '"'))], daemon=True).start()
failed = 0
user = ctypes.windll.user32

def check(name, good, detail=""):
    global failed
    failed += not good
    print("tamam" if good else "HATA ", name, "" if good else detail, flush=True)

def tell(order):
    app.stdin.write(json.dumps(order) + "\n")
    app.stdin.flush()

heard = []
def wait(wanted, seconds=20):
    until = time.time() + seconds
    while time.time() < until:
        try:
            at, word = words.get(timeout=0.1)
        except queue.Empty:
            continue
        heard.append(word)
        if "Page" not in word or word["Page"]["kind"] != "place":
            print("   ", json.dumps(word)[:200], flush=True)
        if wanted(word):
            return word
    return None

kind = lambda name, token: lambda word: word.get("Page", {}).get("kind") == name and word["Page"]["token"] == token
place = lambda token, test: lambda word: kind("place", token)(word) and test(word["Page"])

def window():
    """Pencerenin yeri ve görünürlüğü"""
    found = []
    def look(handle, _):
        name = ctypes.create_unicode_buffer(64)
        user.GetClassNameW(handle, name, 64)
        if name.value == "TuneBoltSite":
            box = wt.RECT()
            user.GetWindowRect(handle, ctypes.byref(box))
            found.append((handle, box.left, box.top, bool(user.IsWindowVisible(handle))))
        return True
    user.EnumWindows(ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)(look), 0)
    return found[0] if found else None

state = {"play": True, "volume": 0.25, "speed": 1.0, "keepPitch": True, "seek": [0, 0.0]}
cookies = [["SAPISID", "abc"], ["__Secure-3PAPISID", "abc"], ["SID", "x"], ["SIDCC", "eski"], ["LOGIN_INFO", "y"], ["__Host-A", "z"]]
def play(token, video, **change):
    confirmed = change.pop("confirmed", False)
    tell({"Open": {"token": token, "video": video, "state": {**state, **change}, "confirmed": confirmed, "cookies": cookies}})

front = user.GetForegroundWindow()
tell("Warm")
time.sleep(4)
begun = time.time()
play(1, "iyiuzun1")
check("çaldı", wait(kind("started", 1), 60))
print(f"    ilk açılış {time.time() - begun:.1f} sn", flush=True)
sent = seen.get(timeout=5)
check("oturum sayfaya gitti", all(name in sent for name in ("SAPISID", "SID", "LOGIN_INFO")), sent)
check("yenilenen çerez geldi", wait(lambda w: "Cookies" in w and ["SIDCC", "yeni"] in w["Cookies"][1]), heard[-3:])
box = window()
check("pencere ekranın dışında, odak almadı", box and box[1] < -10000 and user.GetForegroundWindow() == front, box)
check("görünmeyen sayfada ilerliyor", wait(place(1, lambda p: p["moving"] and p["at"] > 5)), heard[-2:])
tell({"Change": [1, {**state, "play": False}]})
check("durdu", wait(place(1, lambda p: not p["moving"])))
tell({"Change": [1, {**state, "seek": [1, 20.0]}]})
check("sardı ve sürdü", wait(place(1, lambda p: p["moving"] and 20 < p["at"] < 23)))
check("bitti", wait(kind("ended", 1)))

begun = time.time()
play(2, "iyikisa1")
check("ikinci şarkı", wait(kind("started", 2)))
print(f"    ikinci açılış {time.time() - begun:.1f} sn", flush=True)
play(3, "red1")
check("ret", (wait(kind("refused", 3)) or {}).get("Page", {}).get("status") == "AGE_CHECK_REQUIRED")
play(4, "sorotouzun")
check("soru", wait(kind("asks", 4)))
time.sleep(0.5)
box = window()
check("soru penceresi ekranda", box and box[1] > -5000 and box[3], box)
check("yanıttan sonra çaldı", wait(kind("started", 4)))
time.sleep(0.5)
box = window()
check("pencere yine ekranın dışında", box and box[1] < -10000, box)
play(5, "soruzun")
check("soru yeniden", wait(kind("asks", 5)))
user.PostMessageW(window()[0], 0x0010, 0, 0)
check("kapatılınca bildirildi", wait(lambda w: w.get("Closed") == 5))
tell("Rest")
time.sleep(1)
play(6, "iyiuzun6", play=False, seek=[2, 12.0])
time.sleep(2.5)
tell({"Change": [6, {**state, "seek": [2, 12.0]}]})
check("dinlendikten sonra kaldığı yerden", wait(place(6, lambda p: p["moving"] and 12 <= p["at"] < 14)))
size = lambda: [name for _, _, names in os.walk(os.path.join(data, "site")) for name in names if name == "Cookies"]
check("çerezler diske yazılmadı", all(b"SAPISID" not in open(os.path.join(path, name), "rb").read()
      for path, _, names in os.walk(data) for name in names if name == "Cookies"), size())
app.stdin.close()
try:
    app.wait(5)
    check("uygulama kapanınca bitti", True)
except subprocess.TimeoutExpired:
    check("uygulama kapanınca bitti", False)
time.sleep(2)
left = subprocess.run(["tasklist", "/fi", "imagename eq msedgewebview2.exe"], capture_output=True, text=True).stdout
check("tarayıcı süreci kalmadı", "msedgewebview2" not in left, left)
page.kill()
print("HATA sayısı:", failed)
sys.exit(bool(failed))
