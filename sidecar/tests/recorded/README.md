# Recorded responses

Provider replies used by the tests instead of live calls. Each file is a real
response shape from the provider's public API docs, trimmed to the fields the
adapter reads, with made-up ids. No keys and no screenshots of real work.

| File | Endpoint |
| --- | --- |
| `anthropic_messages.json` | `POST https://api.anthropic.com/v1/messages` |
| `anthropic_refusal.json` | same, `stop_reason: "refusal"` |
| `anthropic_cached.json` | same, most of the prompt read from the prompt cache |
| `openai_chat.json` | `POST {base_url}/chat/completions` (OpenAI, Ollama, LM Studio, H Company) |
| `gemini_generate.json` | `POST https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent` |
| `error_401.json` | an auth error body that echoes the key back, to prove redaction |
