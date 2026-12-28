#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
sprecher.py  (v2)  --  Sprecher- und Geschlechts-Erkennung fuer erzaehlende Texte.

Rein regelbasiert. KEIN Modell, KEIN Download, nur Python-Standardbibliothek.

Neu in v2 (behebt typische Fehler):
  * Figuren-Register: zuerst wird bestimmt, WER ueberhaupt als Figur vorkommt
    (Namen, Titel+Folgewoerter, wiederkehrende Personennomen). Nur diese duerfen
    Sprecher werden -> "Pause"/"Worte"/"Ausdruck" als Sprecher entfallen.
  * Sprecher-Verben stark erweitert (befahl, wiederholte, kraechzte, ...).
  * Pronomen-Subjekt ("sagte er") -> letzte genannte Figur, nach Geschlecht.
  * Determiner-Guard: "fluesterte diese Worte" -> Subjekt steht DAVOR.

Ausgabe (Drehbuch):  "Erzaehler: ..."  /  "Name (Geschlecht): ..."
Option --csv : typ;sprecher;geschlecht;text
Aufruf:  python sprecher.py datei.txt [--csv]
"""

import sys
import os
import re
from collections import Counter

# ===========================================================================
# 1. Wortlisten (handgepflegt, eingebettet -- kein Download)
# ===========================================================================

SPEECH_VERBS = {
    # deutsch
    "sagte", "sage", "sagt", "sagen", "gesagt",
    "rief", "rufe", "ruft", "rufen",
    "fragte", "fragt", "fragen", "gefragt",
    "antwortete", "antwortet", "antworten",
    "entgegnete", "entgegnet", "erwiderte", "erwidert",
    "flüsterte", "fluesterte", "flüstert", "fluestert",
    "murmelte", "murmelt", "brummte", "brummt", "knurrte", "knurrt",
    "brüllte", "bruellte", "brüllt", "schrie", "schreit", "kreischte",
    "meinte", "meint", "erklärte", "erklaerte", "erklärt",
    "bemerkte", "bemerkt", "hauchte", "haucht", "stieß", "stiess",
    "stammelte", "stammelt", "jammerte", "jauchzte", "seufzte", "seufzt",
    "lachte", "lacht", "kicherte", "kichert", "grinste", "grinst",
    "verkündete", "verkuendete", "verkündet",
    "befahl", "befiehlt", "befahlen", "gebot", "forderte",
    "wiederholte", "wiederholt", "wiederholten",
    "fügte", "fuegte", "fügten", "ergänzte", "ergaenzte",
    "krächzte", "kraechzte", "krächzen", "schnatterte", "schnattert",
    "fauchte", "zischte", "bellte", "säuselte", "saeuselte", "lallte",
    "antwortete", "presste", "stieß hervor", "wandte ein",
    "raunte", "raunt", "wisperte", "tonte", "grollte", "donnerte",
    "begrüßte", "begruesste", "begrüßt", "grüßte", "grueßte",
    "formte", "formten",
    # englisch
    "said", "says", "say", "replied", "replies", "reply",
    "asked", "asks", "ask", "shouted", "shouts", "whispered", "whispers",
    "answered", "answers", "murmured", "exclaimed", "cried",
    "added", "adds", "called", "calls", "responded", "repeated", "snapped",
    "ordered", "commanded", "growled", "hissed", "barked",
}

# Personennomen -> Geschlecht. Ein Wort HIER gilt als Person (darf Sprecher sein)
NOUN_GENDER = {
    "wirt": "maennlich", "wirtin": "weiblich",
    "nachbar": "maennlich", "nachbarin": "weiblich",
    "mann": "maennlich", "frau": "weiblich",
    "junge": "maennlich", "mädchen": "weiblich", "maedchen": "weiblich",
    "herr": "maennlich", "dame": "weiblich",
    "offizier": "maennlich", "kommandeur": "maennlich",
    "commander": "maennlich", "steuermann": "maennlich",
    "flottenkommandeur": "maennlich", "kapitän": "maennlich",
    "admiral": "maennlich", "general": "maennlich", "pilot": "maennlich",
    "wächter": "maennlich", "ingenieur": "maennlich", "doktor": "maennlich",
    "soldat": "maennlich", "lehrer": "maennlich", "lehrerin": "weiblich",
    "könig": "maennlich", "koenig": "maennlich",
    "königin": "weiblich", "koenigin": "weiblich",
    "prinz": "maennlich", "prinzessin": "weiblich",
    "vater": "maennlich", "mutter": "weiblich",
    "bruder": "maennlich", "schwester": "weiblich",
    "sohn": "maennlich", "tochter": "weiblich",
    "bäcker": "maennlich", "baecker": "maennlich", "bäckerin": "weiblich",
    "schmied": "maennlich", "magd": "weiblich", "hexe": "weiblich",
    "freund": "maennlich", "freundin": "weiblich",
    "fremder": "maennlich", "fremde": "weiblich",
    "heiler": "maennlich", "heilerin": "weiblich", "hostess": "weiblich",
    "king": "maennlich", "queen": "weiblich",
    "prince": "maennlich", "princess": "weiblich",
    "sir": "maennlich", "lady": "weiblich",
    "mr": "maennlich", "mrs": "weiblich", "miss": "weiblich",
    "father": "maennlich", "mother": "weiblich",
    "brother": "maennlich", "sister": "weiblich",
    "captain": "maennlich", "doctor": "maennlich",
    "detektiv": "maennlich", "detective": "maennlich",
    "inspektor": "maennlich", "inspector": "maennlich",
    "kommissar": "maennlich", "wachtmeister": "maennlich",
    "agent": "maennlich", "professor": "maennlich",
    "anwalt": "maennlich", "richter": "maennlich",
    "bürgermeister": "maennlich", "trainer": "maennlich",
    "direktor": "maennlich", "schulleiter": "maennlich",
    "zimmerkameradin": "weiblich", "schülerin": "weiblich",
}

# Titel, die VOR einem Namen stehen koennen: "Fleet Commander Agran Essol"
TITLES = {
    "commander", "kommandeur", "flottenkommandeur", "fleet",
    "steuermann", "kapitän", "admiral", "general", "captain",
    "herr", "frau", "sir", "lady", "lord", "mister", "mr", "mrs", "miss",
    "king", "queen", "prince", "princess", "doctor", "doktor", "meister",
    "namens", "genannt",
}

ORDINALS = {
    "erste": "Erster", "erster": "Erster", "ersten": "Erster",
    "zweite": "Zweiter", "zweiter": "Zweiter", "zweiten": "Zweiter",
    "dritte": "Dritter", "dritter": "Dritter", "dritten": "Dritter",
    "vierte": "Vierter", "vierter": "Vierter", "fünfte": "Fünfter",
    "fuenfte": "Fünfter", "sechste": "Sechster",
}

MALE_PRONOUNS = {"er", "ihn", "ihm", "sein", "seine", "seinem", "seinen",
                 "seiner", "seines", "he", "him", "his"}
FEMALE_PRONOUNS = {"sie", "ihr", "ihre", "ihrem", "ihren", "ihrer", "ihres",
                   "she", "her", "hers"}
PRONOUNS = MALE_PRONOUNS | FEMALE_PRONOUNS

MALE_TITLES = {"herr", "mr", "sir", "lord", "king", "prince", "captain",
               "detektiv", "inspektor", "kommissar", "detective", "inspector"}
FEMALE_TITLES = {"frau", "mrs", "miss", "ms", "lady", "queen", "princess"}

NAMES_MALE = {
    "thomas", "michael", "andreas", "peter", "klaus", "wolfgang", "jürgen",
    "juergen", "stefan", "christian", "martin", "frank", "bernd", "manfred",
    "gerhard", "heinz", "werner", "karl", "hans", "otto", "paul", "erik",
    "jan", "lukas", "jonas", "felix", "max", "moritz", "tobias", "simon",
    "david", "daniel", "markus", "sebastian", "ralf", "olaf", "rolf",
    "dieter", "günter", "guenter", "helmut", "horst", "kurt", "james",
    "john", "robert", "william", "charles", "george", "henry", "arthur",
    "edward", "richard", "joseph", "ben", "tom", "jens", "sven", "agran",
}
NAMES_FEMALE = {
    "anna", "maria", "julia", "sophie", "sophia", "lena", "emma", "marie",
    "laura", "sarah", "nicole", "sandra", "claudia", "andrea", "petra",
    "monika", "ursula", "renate", "karin", "heike", "gabriele", "birgit",
    "susanne", "katrin", "christina", "christine", "sabine", "angelika",
    "ingrid", "helga", "martha", "hannah", "mia", "emilia", "elena",
    "klara", "clara", "greta", "helene", "johanna", "magdalena",
    "elizabeth", "mary", "jane", "emily", "charlotte", "alice",
    "margaret", "catherine", "helen", "susan", "lisa", "eva",
}

# Determiner / Artikel / Praepositionen
DETERMINERS = {
    "der", "die", "das", "dem", "den", "des",
    "ein", "eine", "einen", "einem", "einer", "eines",
    "diese", "dieser", "dieses", "diesen", "diesem",
    "jene", "jener", "jenes", "jenem", "jenen",
    "solche", "solcher", "manche", "mancher",
    "seine", "seinem", "seinen", "seiner", "sein",
    "ihre", "ihrem", "ihren", "ihrer", "ihr",
}
PREPOSITIONS = {
    "aus", "von", "zu", "zum", "zur", "in", "im", "an", "am", "auf", "bei",
    "mit", "nach", "vor", "über", "ueber", "unter", "durch", "für", "fuer",
    "gegen", "ohne", "um", "bis", "jenseits", "hinter", "neben", "zwischen",
    "seit", "trotz", "während", "the", "of", "at", "on", "with", "from",
    "to", "for", "by", "and", "but", "or",
}
STOPWORDS = DETERMINERS | PREPOSITIONS | {
    "und", "oder", "aber", "doch", "denn", "weil", "wenn", "als", "dann",
    "er", "sie", "es", "ich", "du", "wir", "ihr", "man", "sich",
    "nicht", "nur", "auch", "schon", "noch", "immer", "wieder", "so",
    "da", "hier", "dort", "jetzt", "heute", "morgen", "gestern", "einmal",
    "he", "she", "it", "they", "i", "you", "we", "was", "were", "is",
    "are", "his", "her", "their", "this", "that", "there", "then",
    "januar", "februar", "märz", "maerz", "april", "mai", "juni", "juli",
    "august", "september", "oktober", "november", "dezember",
    "erzähler", "erzaehler", "kapitel",
}

# Abstrakta / Dinge, die KEINE Figur sind (Regel gegen Fehlzuordnung)
COMMON_NOUNS = {
    "pause", "pausen", "wort", "worte", "wörter", "ausdruck", "stimme",
    "stimmen", "art", "klasse", "welt", "welten", "rat", "blick", "blicke",
    "idee", "ideen", "sekunde", "sekunden", "minute", "minuten", "moment",
    "momente", "tradition", "zeichen", "reise", "suche", "gedanke",
    "gedanken", "frustration", "verschwendung", "problem", "eroberung",
    "reich", "imperium", "kontakt", "ruhm", "grenze", "grenzen", "zukunft",
    "dekret", "dekrete", "krieg", "kriege", "kampf", "kämpfe", "waffe",
    "waffen", "orbit", "terrain", "terrains", "ressourcen", "umlaufbahn",
    "sonne", "sonnen", "system", "systeme", "planet", "planeten", "zentrum",
    "nähe", "naehe", "dunkelheit", "lichtblitze", "fusionsreaktor",
    "warpantrieb", "triebwerk", "triebwerke", "flotte", "flotten", "schiff",
    "schiffe", "hologramm", "holo", "display", "anzeige", "anzeigen",
    "aufmerksamkeit", "datenbildschirme", "bildschirm", "position",
    "metamorphose", "stellung", "gesellschaft", "antwort", "antworten",
    "jahr", "jahre", "zeit", "zeiten", "zyklus", "zyklen", "feder", "federn",
    "kralle", "krallen", "fußkrallen", "hinterkrallen", "hinterarm",
    "hinterarme", "oberarm", "oberarme", "unterbauch", "hals", "auge",
    "augen", "muskulatur", "augenbrauen", "heck", "geländer", "geraender",
    "heimatplanet", "heimatplaneten", "baum", "bäume", "ast", "äste",
    "aesten", "körper", "koerper", "organ", "organe", "inhalt", "hull",
    "blut", "wut", "verärgerung", "veraergerung", "besorgnis", "angst",
    "schmerz", "schmerzen", "gurgeln", "kolonie", "geschenk", "verlobte",
    "nestpartnerin", "herrscher", "juwel", "anblick", "entdeckung",
    "straftat", "tod", "todesstrafe", "faden", "fäden", "vertreter",
    "grund", "boden", "luft", "seite", "seiten", "kern", "kernwelt",
    "space", "flotte", "weg", "schritt", "hand", "hände", "kapitel",
    "kontakt", "länder", "ländereien", "einnahmen", "verwaltung", "scan",
    "scanaufnahme", "aufnahme", "licht", "strahlen", "aura", "bild",
    "größe", "groesse", "schnabel", "krächzer", "kraechzer", "stacheln",
    "mandibeln", "material", "stahl", "lichtjahre", "lichtjahr",
    "soldaten", "bestien", "bestie", "lebensform", "lebensformen", "typ",
    "dinge", "wesen", "raumschiff", "frachter", "programm", "systeme",
    "brücke", "bruecke", "kommandobrücke", "freude", "abscheu", "zorn",
    "liebe", "hass", "trauer", "glück", "glueck", "stolz", "eifer", "eile",
    "stimmung", "laune", "hoffnung", "sorge", "furcht", "schrecken",
    "überraschung", "erleichterung", "neugier", "eifersucht", "gier",
    "schlaf", "traum", "geist", "seele", "herz", "verstand", "vernunft",
    "wissen", "kraft", "macht", "stärke", "schwäche", "geduld", "ruhe",
    "stille", "schweigen", "lärm", "echo", "hall", "schatten", "glanz",
    "farbe", "klang", "ton", "geräusch", "musik", "satz", "sprache",
    "name", "namen", "titel", "rang", "ehre", "sieg", "niederlage", "mord",
    "leben", "stunde", "tag", "nacht", "weltraum", "all", "universum",
    "galaxis", "stern", "sterne", "mond", "sonnensystem", "augenblick",
    "einfall", "gedanke", "gefahr", "letztes", "erstes", "rest", "teil",
    "tür", "tuer", "zimmer", "haus", "häuser", "gebäude", "gebaeude",
    "schule", "anwesen", "schloss", "auto", "koffer", "treppe", "stock",
    "speiseraum", "bibliothek", "unterricht", "abendessen", "erwartung",
    "erwartungen", "ablehnung", "schein", "eindruck", "gesicht", "inhalt",
    "gespräch", "gespraech", "verabschiedung", "worte", "worten", "moment",
    "bett", "betten", "lehrplan", "schüler", "schueler", "jungs", "ecke",
    "richtung", "seite", "anfängliche", "anfaengliche",
}

WORD_RE = re.compile(r"[A-Za-zÄÖÜäöüß]+")
CAPWORD_RE = re.compile(r"^[A-ZÄÖÜ]")

QUOTE_PAIRS = [
    ("\u201e", "\u201c"),   # „ ... "
    ("\u201e", '"'),        # „ ... "
    ("\u00bb", "\u00ab"),   # » ... «
    ("\u201c", "\u201d"),   # " ... "
    ("\u2018", "\u2019"),   # ‚ ... '
    ('"', '"'),             # " ... "
    ("'", "'"),             # ' ... '
]

DASH_LINE_RE = re.compile(r"^\s*[\u2013\u2014-]\s+")


# ===========================================================================
# 2. Segmentierung  (unveraendert v1)
# ===========================================================================

def find_quote_spans(text):
    spans = []
    for open_q, close_q in QUOTE_PAIRS:
        i = 0
        while True:
            s = text.find(open_q, i)
            if s == -1:
                break
            e = text.find(close_q, s + len(open_q))
            if e == -1:
                break
            spans.append((s, e + len(close_q)))
            i = e + len(close_q)
    spans.sort()
    merged = []
    for s, e in spans:
        if merged and s <= merged[-1][1]:
            merged[-1] = (merged[-1][0], max(merged[-1][1], e))
        else:
            merged.append((s, e))
    return merged


NARRATOR = "Ich"


def clean_text(text):
    """Markdown-Links [Text](url) -> Text."""
    return re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", text)


def segment_paragraph(para):
    stripped = para.strip()

    # Fall A: Geviertstrich-Dialog
    if DASH_LINE_RE.match(para):
        m = re.match(r"^\s*[\u2013\u2014-]\s+(.*)$", para, re.S)
        speech = m.group(1).strip() if m else stripped
        frame = ""
        cut = speech.rfind(", ")
        if cut != -1:
            tail = speech[cut + 2:].strip().rstrip(".").strip()
            if any(w.lower() in SPEECH_VERBS for w in WORD_RE.findall(tail)):
                frame = tail
                speech = speech[:cut].strip()
        if not frame:
            m2 = re.search(
                r"([A-Za-zÄÖÜäöüß]+)\s+(er|sie|es|ich|ihn|ihm|ihr|he|she|they)"
                r"\s*[.!?\u2026]?\s*$", speech)
            if m2 and m2.group(1).lower() in SPEECH_VERBS:
                frame = m2.group(0).strip()
                speech = speech[:m2.start()].strip()
        rest = ""
        if not frame:
            m3 = re.match(r"(.{1,80}?[.!?\u2026])\s+(-\s*\S.*)$", speech, re.S)
            if m3:
                speech = m3.group(1).strip()
                rest = m3.group(2).lstrip("-\u2013\u2014 ").strip()
                frame = rest
        out = [{"typ": "rede", "text": speech, "frame": frame}]
        if rest:
            out.append({"typ": "erzaehler", "text": rest, "frame": ""})
        return out

    spans = find_quote_spans(para)
    if not spans:
        return [{"typ": "erzaehler", "text": stripped, "frame": ""}]

    segs, pos = [], 0
    for s, e in spans:
        if s > pos:
            narr = para[pos:s].strip()
            if narr:
                segs.append(("erzaehler", narr))
        speech = para[s:e].strip()
        if speech:
            segs.append(("rede", speech))
        pos = e
    if pos < len(para):
        narr = para[pos:].strip()
        if narr:
            segs.append(("erzaehler", narr))

    # jeder Rede ihren NAECHSTEN Begleitsatz geben (nicht den ganzen Absatz)
    out = []
    for i, (typ, text) in enumerate(segs):
        if typ == "rede":
            frame = ""
            if i + 1 < len(segs) and segs[i + 1][0] == "erzaehler":
                frame = segs[i + 1][1]
            elif i - 1 >= 0 and segs[i - 1][0] == "erzaehler":
                frame = segs[i - 1][1]
            out.append({"typ": "rede", "text": text, "frame": frame})
        else:
            out.append({"typ": "erzaehler", "text": text, "frame": ""})
    return out


# ===========================================================================
# 3. Figuren-Register
# ===========================================================================

def build_registry(text):
    """dict: lower -> (Anzeigeform, stark). stark = zuverlaessige Figur."""
    reg = {}
    toks = WORD_RE.findall(text)

    def add(low, disp, strong):
        if low in reg:
            reg[low] = (reg[low][0], reg[low][1] or strong)
        else:
            reg[low] = (disp, strong)

    # a) Namen nach Titel:  "Fleet Commander Agran Essol", "Steuermann Aushikk"
    for i, w in enumerate(toks):
        if w.lower() in TITLES:
            count = 0
            for j in range(i + 1, len(toks)):
                nw = toks[j]
                if count >= 2:
                    break
                if nw.lower() in STOPWORDS:
                    break
                if CAPWORD_RE.match(nw):
                    add(nw.lower(), nw, True)
                    count += 1
                else:
                    break

    # b) Vornamen-Listen
    for w in toks:
        if w.lower() in NAMES_MALE or w.lower() in NAMES_FEMALE:
            add(w.lower(), w, True)

    # c) Personenbegriffe (Kommandeur, Offizier, Wirt ...) gelten als Figur
    disp = {}
    for w in toks:
        if CAPWORD_RE.match(w):
            disp.setdefault(w.lower(), w)
    for low in NOUN_GENDER:
        if low in disp:
            add(low, disp[low], True)

    # c2) Rang + Rolle: "Dritte Offizier" -> Anzeige "Dritter Offizier"
    for i, w in enumerate(toks):
        if CAPWORD_RE.match(w) and w.lower() in ORDINALS and i + 1 < len(toks):
            r = toks[i + 1]
            if r.lower() in NOUN_GENDER and CAPWORD_RE.match(r):
                reg[r.lower()] = (ORDINALS[w.lower()] + " " + r, True)

    # d) wiederkehrende Grossworte (>=3x), kein Abstraktum -> schwache Figur
    cap = Counter(w.lower() for w in toks if CAPWORD_RE.match(w))
    for low, c in cap.items():
        if c >= 3 and low not in STOPWORDS and low not in COMMON_NOUNS \
                and low not in SPEECH_VERBS:
            add(low, disp[low], False)

    return reg


# ===========================================================================
# 4. Sprecher-Zuweisung
# ===========================================================================

def _candidates(frame, registry):
    toks = WORD_RE.findall(frame)
    cand = {}
    for i, w in enumerate(toks):
        low = w.lower()
        prev = toks[i - 1].lower() if i > 0 else ""
        if low in registry or low in NOUN_GENDER:
            cand[i] = (w, prev)
    return toks, cand


def _ok(word, prev):
    if prev not in DETERMINERS:
        return True
    return word.lower() in NOUN_GENDER     # "der Wirt" erlaubt, "der Berge" nicht


def _is_strong(word, registry):
    e = registry.get(word.lower())
    if e is not None:
        return bool(e[1])
    return word.lower() in NOUN_GENDER


def _first_candidate(cand, registry):
    """Erste STARKE Figur (sonst erste Figur) im frame."""
    fallback = None
    for j in sorted(cand):
        w = cand[j][0]
        if _is_strong(w, registry):
            return w
        if fallback is None:
            fallback = w
    return fallback


def attribute_speaker(frame, registry):
    """-> Name | 'PRONOUN' | None"""
    if not frame:
        return None
    toks, cand = _candidates(frame, registry)

    for i, t in enumerate(toks):
        if t.lower() not in SPEECH_VERBS:
            continue
        nxt = toks[i + 1].lower() if i + 1 < len(toks) else ""

        if nxt in ("ich", "mich", "mir", "i", "me"):
            return ("SELF", nxt)

        if nxt in PRONOUNS:
            return ("PRON", nxt)

        if nxt in DETERMINERS:
            # "der <Person>" -> danach suchen; sonst Subjekt davor
            for j in range(i + 1, min(len(toks), i + 4)):
                if j in cand and _ok(cand[j][0], cand[j][1]):
                    return cand[j][0]
            for j in range(i - 1, -1, -1):
                if j in cand and _ok(cand[j][0], cand[j][1]):
                    return cand[j][0]
            return _first_candidate(cand, registry)

        for j in range(i + 1, min(len(toks), i + 4)):
            if j in cand and _ok(cand[j][0], cand[j][1]):
                return cand[j][0]
        for j in range(i - 1, max(-1, i - 4), -1):
            if j in cand and _ok(cand[j][0], cand[j][1]):
                return cand[j][0]

    # Fallback: erste zuverlaessige Figur im frame
    return _first_candidate(cand, registry)


def frame_is_only_tag(narr):
    s = narr.strip().strip(",;:").strip()
    if len(s) > 70:
        return False
    verbs = [w.lower() for w in WORD_RE.findall(s)]
    return any(v in SPEECH_VERBS for v in verbs)


def strip_leading_tag(narr):
    """Fuehrenden Redebegleitsatz aus dem Erzaehltext loesen:
       'entgegnete ich leicht frustriert. Somit ...' -> 'Somit ...'"""
    parts = narr.split(". ", 1)
    if len(parts) == 2:
        w0 = WORD_RE.findall(parts[0])
        if w0 and w0[0].lower() in SPEECH_VERBS and len(parts[0]) < 40:
            return parts[1].strip()
    return narr


def narrator_gender(text):
    """Geschlecht des Ich-Erzaehlers, nur bei klaren Hinweisen."""
    t = text.lower()
    male = sum(t.count(w) for w in
               ("bester freund", "als mann", "mein schwanz", "mein glied",
                "meinen schwanz", "meine eier", "mein bart", "mein sohn"))
    fem = sum(t.count(w) for w in
              ("beste freundin", "als frau", "meine muschi", "mein busen",
               "meine brüste", "meine brueste", "meinen busen", "meine tochter"))
    if male > fem:
        return "maennlich"
    if fem > male:
        return "weiblich"
    return "unbekannt"


# --- Namen-Tabelle (editierbar: namen.csv) ---------------------------------

NAME_TABLE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "namen.csv")


def _norm_gender(v):
    v = v.strip().lower()
    if v in ("m", "male", "man", "mann", "maennlich", "männlich"):
        return "maennlich"
    if v in ("w", "f", "female", "woman", "frau", "weiblich"):
        return "weiblich"
    return "unbekannt"


def load_name_table():
    """Namen-Tabelle aus namen.csv (Semikolon).
       Formate:  Name;Geschlecht   ODER   Schluessel;Anzeigename;Geschlecht
       Die Zeile mit Schluessel 'Ich' setzt den Ich-Erzaehler (Name + Geschlecht)."""
    tab = {}
    if os.path.exists(NAME_TABLE):
        with open(NAME_TABLE, encoding="utf-8") as fh:
            for line in fh:
                line = line.strip()
                if not line or line.startswith("#"):
                    continue
                parts = [p.strip() for p in line.split(";")]
                if len(parts) < 2 or not parts[0]:
                    continue
                if parts[0].lower() in ("name", "schluessel", "schlüssel"):
                    continue
                if len(parts) >= 3:
                    tab[parts[0].lower()] = (parts[1] or parts[0],
                                             _norm_gender(parts[2]))
                else:
                    tab[parts[0].lower()] = (parts[0], _norm_gender(parts[1]))
    return tab


def self_intro(speech):
    """'Ich bin Anne.' / 'Mein Name ist X' -> Figur stellt sich selbst vor."""
    m = re.search(r"\b(?:ich bin|ich heiße|ich heisse|mein name ist|"
                  r"hier ist|hier spricht)\s+([A-ZÄÖÜ][A-Za-zÄÖÜäöüß]+)",
                  speech, re.I)
    return m.group(1) if m else None


def _quote_balance(text):
    """Ueberschuss an OEFFNENDEN Anfuehrungszeichen (>0 = Zitat noch offen)."""
    opens = text.count("\u201e") + text.count("\u00bb")
    closes = (text.count("\u201c") + text.count("\u00ab")
              + text.count('"') + text.count("'"))
    return opens - closes


def merge_paragraphs(text):
    """Absatz mit noch offenem Anfuehrungszeichen mit dem naechsten
       zusammenziehen (Zitat laeuft ueber die Absatzgrenze)."""
    paras = [p for p in re.split(r"\n\s*\n", text) if p.strip()]
    out, buf = [], ""
    for p in paras:
        buf = (buf + " " + p) if buf else p
        if _quote_balance(buf) > 0:
            continue
        out.append(buf)
        buf = ""
    if buf:
        out.append(buf)
    return out


# ===========================================================================
# 5. Geschlecht
# ===========================================================================

def gender_of(name, text):
    low = name.lower()
    if low in NOUN_GENDER:
        return NOUN_GENDER[low]
    if low in NAMES_MALE:
        return "maennlich"
    if low in NAMES_FEMALE:
        return "weiblich"

    male = female = 0
    for t in FEMALE_TITLES:
        if re.search(re.escape(t) + r"\s+" + re.escape(name), text, re.I):
            female += 4
    for t in MALE_TITLES:
        if re.search(re.escape(t) + r"\s+" + re.escape(name), text, re.I):
            male += 4
    if low.endswith(("a", "e", "ine", "ina", "ika", "ella", "ette")):
        female += 1
    if low.endswith(("o", "us", "er", "ard", "ald", "ich")):
        male += 1

    for sent in re.split(r"(?<=[.!?\u2026])\s+|\n+", text):
        if re.search(r"\b" + re.escape(name) + r"\b", sent):
            for w in WORD_RE.findall(sent.lower()):
                if w in MALE_PRONOUNS:
                    male += 1
                elif w in FEMALE_PRONOUNS:
                    female += 1

    if male == 0 and female == 0:
        return "unbekannt"
    if male > female:
        return "maennlich"
    if female > male:
        return "weiblich"
    return "unbekannt"


# ===========================================================================
# 6. Hauptverarbeitung
# ===========================================================================

def process(text):
    text = clean_text(text)
    paragraphs = merge_paragraphs(text)

    raw = []
    for para in paragraphs:
        for s in segment_paragraph(para):
            raw.append((s["typ"], s["text"], s["frame"]))

    table = load_name_table()
    registry = build_registry(text)
    for low, (disp, g) in table.items():          # Tabelle = starke Figuren
        if low != "ich":
            registry[low] = (disp, True)

    names = sorted({v[0] for v in registry.values()})
    genders = {nm: gender_of(nm, text) for nm in names}
    for low, (disp, g) in table.items():          # Tabelle sticht Heuristik
        if low != "ich" and g != "unbekannt":
            genders[disp] = g

    narrator_disp = NARRATOR
    narr_g = narrator_gender(text)
    if "ich" in table:
        d, g = table["ich"]
        if d:
            narrator_disp = d
        if g != "unbekannt":
            narr_g = g

    last_named = last_male = last_female = None

    def remember(disp):
        nonlocal last_named, last_male, last_female
        last_named = disp
        g = genders.get(disp) or NOUN_GENDER.get(disp.lower(), "")
        if g == "weiblich":
            last_female = disp
        elif g == "maennlich":
            last_male = disp

    lines = []
    for typ, t, frame in raw:
        if typ == "erzaehler":
            for w in WORD_RE.findall(t):
                e = registry.get(w.lower())
                if e:                          # auch schwache Figuren merken
                    remember(e[0])
            t2 = strip_leading_tag(t)
            if not t2 or frame_is_only_tag(t2):
                continue
            lines.append(("Erzaehler", "", t2))
            continue

        sp = attribute_speaker(frame, registry)
        intro = self_intro(t)
        if intro:                              # Selbstvorstellung schlaegt alles
            e = registry.get(intro.lower())
            sp = e[0] if e else intro
        elif isinstance(sp, tuple):
            if sp[0] == "SELF":                # ich-Erzaehler spricht
                sp = NARRATOR
            else:                              # Pronomen -> nach Geschlecht
                pr = sp[1]
                if pr in FEMALE_PRONOUNS and last_female:
                    sp = last_female
                elif pr in MALE_PRONOUNS and last_male:
                    sp = last_male
                else:
                    sp = last_named
        elif sp is None:
            sp = last_named

        if sp == NARRATOR:
            lines.append((narrator_disp, narr_g, t))
        elif sp:
            e = registry.get(sp.lower())
            disp = e[0] if e else sp
            g = genders.get(disp) or NOUN_GENDER.get(disp.lower(), "unbekannt")
            remember(disp)
            lines.append((disp, g, t))
        else:
            lines.append(("(unbekannt)", "unbekannt", t))
    return lines


def format_script(lines):
    out = []
    for name, gender, text in lines:
        if name == "Erzaehler":
            out.append(f"Erzaehler: {text}")
        elif gender and gender != "unbekannt":
            out.append(f"{name} ({gender}): {text}")
        else:
            out.append(f"{name}: {text}")
    return "\n".join(out)


def format_csv(lines):
    out = ["typ;sprecher;geschlecht;text"]
    for name, gender, text in lines:
        typ = "erzaehler" if name == "Erzaehler" else "figur"
        sp = "" if name == "Erzaehler" else name
        ge = "" if name == "Erzaehler" else gender
        safe = text.replace(";", ",").replace("\n", " ")
        out.append(f"{typ};{sp};{ge};{safe}")
    return "\n".join(out)


def analyze(text):
    """Vollstaendiges Ergebnis als dict (fuer Web-UI und MCP-Server)."""
    lines = process(text)
    segments, figuren = [], {}
    n_erz = n_rede = 0
    for i, (name, gender, t) in enumerate(lines, 1):
        typ = "erzaehler" if name == "Erzaehler" else "figur"
        if typ == "erzaehler":
            n_erz += 1
        else:
            n_rede += 1
            f = figuren.setdefault(name, {"name": name, "geschlecht": gender,
                                          "beitraege": 0})
            f["beitraege"] += 1
        segments.append({
            "nr": i, "typ": typ,
            "sprecher": "" if typ == "erzaehler" else name,
            "geschlecht": "" if typ == "erzaehler" else gender,
            "text": t,
        })
    figuren_list = sorted(figuren.values(),
                          key=lambda x: (-x["beitraege"], x["name"]))
    return {
        "segments": segments,
        "figuren": figuren_list,
        "drehbuch": format_script(lines),
        "csv": format_csv(lines),
        "stats": {"segmente": len(segments), "erzaehler": n_erz,
                  "rede": n_rede, "figuren": len(figuren_list)},
    }


def main():
    args = sys.argv[1:]
    want_csv = "--csv" in args
    args = [a for a in args if a != "--csv"]

    if args:
        with open(args[0], "r", encoding="utf-8") as fh:
            text = fh.read()
    else:
        text = sys.stdin.read()

    lines = process(text)
    print(format_script(lines))
    if want_csv:
        print("\n--- CSV ---")
        print(format_csv(lines))


if __name__ == "__main__":
    main()
