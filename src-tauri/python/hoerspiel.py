# Adapter Page Reader -> sprecher.py. Liest JSON von stdin, schreibt JSON nach stdout.
# sprecher.py bleibt unveraendert und wird hier nur umhuellt.
import io, json, os, re, sys, types

req = json.load(sys.stdin)
mod = types.ModuleType("sprecher")
mod.__file__ = os.path.abspath("sprecher.py")
exec(compile(req["engine"], "sprecher.py", "exec"), mod.__dict__)

mod.NAME_TABLE = os.devnull
mod.open = lambda *a, **k: io.StringIO(req["names"])
table_of = mod.load_name_table

def load_name_table():
    table = table_of()
    for name in req["figures"]:
        if name not in ("?", "Erzähler"):
            table.setdefault(name.lower(), (name, "unbekannt"))
    return table

# Sicherheit je Redebeitrag: nur ein direkt erkannter Name gilt als sicher.
found = []
attribute = mod.attribute_speaker

def attribute_speaker(frame, registry):
    result = attribute(frame, registry)
    found.append(isinstance(result, str))
    return result

mod.load_name_table = load_name_table
mod.attribute_speaker = attribute_speaker
text = req["text"]
lines = mod.process(text)

blocks, figures, cursor, speech = [], {}, 0, 0

def add(speaker, part, confidence, skip=False):
    block = {"id": "script-%d" % len(blocks), "speaker": speaker,
             "text": part, "confidence": confidence}
    if skip:
        block["skip"] = True
    blocks.append(block)

def spoken(part):
    return any(c.isalnum() for c in part)

# Ausgelassene Begleitsaetze bleiben als stumme Bloecke erhalten.
def gap(end):
    part = text[cursor:end].strip().strip(",;:\u2013\u2014- ").strip()
    if spoken(part):
        add("Erzähler", part, "certain", True)

for name, gender, line in lines:
    certain = True
    if name != "Erzaehler":
        certain = found[speech] or bool(mod.self_intro(line))
        speech += 1
    if not spoken(line):
        continue
    words = r"\s+".join(map(re.escape, line.split()))
    match = re.compile(words).search(text, cursor)
    if not match:
        sys.exit("Textstelle nicht wiedergefunden: " + line[:80])
    gap(match.start())
    if name == "Erzaehler":
        add("Erzähler", match.group(), "certain")
    elif name == "(unbekannt)":
        add("?", match.group(), "open")
    else:
        add(name, match.group(), "certain" if certain else "suggested")
        figures[name] = gender
    cursor = match.end()
gap(len(text))

json.dump({"blocks": blocks,
           "figures": ["Erzähler"] + list(figures),
           "genders": figures}, sys.stdout)
