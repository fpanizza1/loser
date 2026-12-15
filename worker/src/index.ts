// POST /v1/label or /v1/plate {image: base64 JPEG, media_type} with "Authorization: Bearer <LOSER_TOKEN>"
// → JSON (the same shape the app's direct providers return).
import Anthropic from "@anthropic-ai/sdk";

interface Env {
  ANTHROPIC_API_KEY: string;
  LOSER_TOKEN: string;
  MODEL: string;
}

const LABEL_PROMPT = `This photo should show the nutrition facts table of a packaged food. Read it and return the values \
per 100 g (or per 100 ml for drinks: set per_100 to "ml"). If the table only gives values per serving, convert them to \
per 100 using the stated serving weight and say so in notes. If energy is only in kJ, convert to kcal (divide by 4.184). \
Use null for anything the label doesn't show; never guess numbers that aren't printed. List the serving sizes the label \
states, with their weight in grams (or ml for drinks). If a serving is expressed as multiple countable items — for example \
"20 g (4 units)", "30 g (3 cookies)", "40 g (2 slices)", or "Porción: 25 g (5 galletitas)" — ALWAYS include a \
single-item entry first by dividing the serving weight by the count (e.g. {"label": "1 unit", "grams": 5}, \
{"label": "1 cookie", "grams": 10}, {"label": "1 slice", "grams": 20}), followed by the stated serving \
(e.g. {"label": "1 portion (4 units)", "grams": 20}). If the package also prints a whole-pack or single-container \
weight, you may include that too. name and brand only if printed on the visible part of the package. confidence: \
high when the table is sharp and complete, medium when some values were hard to read, low when much is unreadable or \
this isn't a nutrition table (then explain in notes). Return only the JSON.`;

const PLATE_PROMPT = `This photo should show a plate, bowl, or meal of food. Identify each visible food item, \
estimate its portion weight in grams, and estimate its calories (kcal) and macros (protein, carbs, fat in grams). \
Account for likely cooking fats, sauces, or dressings when visible. Return a short name for the overall meal, \
the list of items, and the total kcal, protein, carbs, and fat for the whole plate. \
confidence: high when the foods and portions are clear, medium for typical visual estimates with some uncertainty \
(hidden oils, depth), low when the photo is unclear or doesn't show food (then explain in notes). \
Keep notes brief (e.g. key portion or cooking-oil assumptions). Return only the JSON.`;

const num = { type: ["number", "null"] };
const str = { type: ["string", "null"] };
const LABEL_SCHEMA = {
  type: "object",
  additionalProperties: false,
  required: ["name", "brand", "per_100", "kcal", "protein", "carbs", "sugar", "fat", "sat_fat", "fibre", "salt", "servings", "confidence", "notes"],
  properties: {
    name: str, brand: str,
    per_100: { type: "string", enum: ["g", "ml"] },
    kcal: num, protein: num, carbs: num, sugar: num, fat: num, sat_fat: num, fibre: num, salt: num,
    servings: {
      type: "array",
      items: {
        type: "object",
        additionalProperties: false,
        required: ["label", "grams"],
        properties: { label: { type: "string" }, grams: { type: "number" } },
      },
    },
    confidence: { type: "string", enum: ["high", "medium", "low"] },
    notes: str,
  },
};

const PLATE_SCHEMA = {
  type: "object",
  additionalProperties: false,
  required: ["name", "items", "kcal", "protein", "carbs", "fat", "confidence", "notes"],
  properties: {
    name: str,
    items: {
      type: "array",
      items: {
        type: "object",
        additionalProperties: false,
        required: ["name", "grams", "kcal", "protein", "carbs", "fat"],
        properties: {
          name: { type: "string" },
          grams: num,
          kcal: { type: "number" },
          protein: num,
          carbs: num,
          fat: num,
        },
      },
    },
    kcal: num,
    protein: num,
    carbs: num,
    fat: num,
    confidence: { type: "string", enum: ["high", "medium", "low"] },
    notes: str,
  },
};

const MAX_IMAGE = 5 * 1024 * 1024;

const error = (status: number, message: string) => Response.json({ error: message }, { status });

/** Constant-time comparison of the bearer token. */
function sameToken(a: string, b: string): boolean {
  const x = new TextEncoder().encode(a);
  const y = new TextEncoder().encode(b);
  if (x.length !== y.length) return false;
  let d = 0;
  for (let i = 0; i < x.length; i++) d |= x[i] ^ y[i];
  return d === 0;
}

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);
    if (req.method !== "POST" || (url.pathname !== "/v1/label" && url.pathname !== "/v1/plate")) return error(404, "Not found");
    const isPlate = url.pathname === "/v1/plate";
    const prompt = isPlate ? PLATE_PROMPT : LABEL_PROMPT;
    const schema = isPlate ? PLATE_SCHEMA : LABEL_SCHEMA;
    const auth = req.headers.get("authorization") ?? "";
    if (!env.LOSER_TOKEN || !sameToken(auth.replace(/^Bearer\s+/i, ""), env.LOSER_TOKEN)) return error(401, "Bad token");

    let image: string;
    try {
      const body = (await req.json()) as { image?: unknown };
      if (typeof body.image !== "string" || body.image.length === 0) return error(400, "No image");
      image = body.image;
    } catch {
      return error(400, "Bad JSON");
    }
    if (image.length > MAX_IMAGE) return error(413, "Image too large");

    const client = new Anthropic({ apiKey: env.ANTHROPIC_API_KEY });
    let res;
    try {
      res = await client.beta.messages.create({
        model: env.MODEL || "claude-opus-5-5",
        max_tokens: 16000,
        betas: ["server-side-fallback-2026-07-01"],
        fallbacks: "default",
        output_config: { effort: "medium", format: { type: "json_schema", schema } },
        messages: [{
          role: "user",
          content: [
            { type: "image", source: { type: "base64", media_type: "image/jpeg", data: image } },
            { type: "text", text: prompt },
          ],
        }],
      } as any);
    } catch (e) {
      const status = e instanceof Anthropic.APIError && e.status ? e.status : 502;
      return error(status === 401 ? 502 : status, "The model couldn't be reached");
    }

    if (res.stop_reason === "refusal") return error(422, "The model declined this photo");
    if (res.stop_reason === "max_tokens") return error(502, "The answer was cut off");
    const text = res.content.flatMap((b: any) => (b.type === "text" ? [b.text] : [])).join("");
    try {
      return Response.json(JSON.parse(text));
    } catch {
      return error(502, "The model didn't return JSON");
    }
  },
};
