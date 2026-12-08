// Variáveis dinâmicas que o núcleo gera no envio (crates/raven-core/src/vars.rs).
// Os rótulos são chaves de tradução: quem mostra chama t(label).
export const DYNAMIC_VARS: { key: string; label: string }[] = [
  { key: "$uuid", label: "UUID v4 aleatório" },
  { key: "$guid", label: "UUID v4 aleatório (Postman)" },
  { key: "$randomUUID", label: "UUID v4 aleatório (Postman)" },
  { key: "$timestamp", label: "segundos desde 1970" },
  { key: "$timestampMs", label: "milissegundos desde 1970" },
  { key: "$isoTimestamp", label: "data e hora ISO 8601, UTC" },
  { key: "$isoDate", label: "data ISO 8601 (AAAA-MM-DD)" },
  { key: "$randomInt", label: "inteiro de 0 a 1000" },
  { key: "$randomBoolean", label: "true ou false" },
  { key: "$randomEmail", label: "e-mail aleatório" },
  { key: "$randomFirstName", label: "nome aleatório" },
  { key: "$randomLastName", label: "sobrenome aleatório" },
];
