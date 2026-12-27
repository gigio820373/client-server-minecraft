import { expect, test } from "vitest";
import { explain, stage } from "../src/messages";

test("errors people meet are in Italian", () => {
  expect(explain("port 25565 is already in use: os error 10048")).toMatch(/^La porta 25565 è già occupata/);
  expect(explain("stop the server first")).toBe("Prima ferma il server.");
  expect(explain("creating instance 'Casa': UNIQUE constraint failed: instance.name")).toContain("si chiama Casa");
  expect(explain("downloading https://x: requesting https://x: error sending request for url")).toContain("Internet");
  expect(explain("downloading https://x: spazio su disco insufficiente: servono 900 MB liberi, ce ne sono 20")).toBe(
    "Spazio su disco insufficiente: servono 900 MB liberi, ce ne sono 20.",
  );
});

test("an error nobody translated is shown, starting like a sentence", () => {
  expect(explain("il file è troppo grande")).toBe("Il file è troppo grande");
  expect(explain(new Error("something new"))).toBe("Something new");
});

test("stages", () => {
  expect(stage("downloading Java 21")).toBe("Scarico Java 21");
  expect(stage("running the forge installer")).toBe("Installo forge");
  expect(stage("altro")).toBe("altro");
});
