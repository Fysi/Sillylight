// Checks that api/openapi.json is valid OpenAPI 3.1, because the app's models are checked against it.

import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { Validator } from "@seriousme/openapi-schema-validator";
import Ajv2020 from "ajv/dist/2020.js";

/** Every schema in there, by where it is. */
function schemas(value, path = "") {
  if (typeof value !== "object" || value === null) return [];
  return Object.entries(value).flatMap(([key, inner]) => {
    const here = `${path}/${key}`;
    const isSchema = key === "schema" || path === "/components/schemas";
    return isSchema ? [[here, inner]] : schemas(inner, here);
  });
}

/** What is wrong with an OpenAPI document. Nothing, if it is valid. */
export async function mistakes(document) {
  const validator = new Validator();
  const { errors } = await validator.validate(document);
  if (errors) return [errors].flat();
  if (validator.version !== "3.1") return [`it is OpenAPI ${validator.version}`];
  // OpenAPI leaves the inside of a schema to JSON Schema, and so does the validator above.
  const ajv = new Ajv2020.default({ strict: false, logger: false });
  return schemas(document).flatMap(([where, schema]) =>
    ajv.validateSchema(schema) ? [] : [`${where}: ${ajv.errorsText()}`],
  );
}

if (process.argv[1] === import.meta.filename) {
  const found = await mistakes(JSON.parse(readFileSync(resolve(import.meta.dirname, "../../openapi.json"), "utf8")));
  if (found.length > 0) {
    console.error("openapi.json is not valid OpenAPI 3.1", found);
    process.exit(1);
  }
}
