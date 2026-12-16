# Ops Mon profile and result notes

An Ops Mon v1 profile uses one source per host. Example:

```json
{
  "version": 1,
  "hosts": [
    {"id": "local", "local": true},
    {"id": "dev", "label": "Development", "ssh": "dev"}
  ]
}
```

The SSH alias is an existing operator-approved OpenSSH entry. Do not store credentials in a profile or turn off host verification. For a new named set, choose an explicit file such as `${XDG_CONFIG_HOME:-$HOME/.config}/ndu/profiles/team.json` and pass its full path. Keep the existing default when the user asks for a separate named profile. Do not discover and add unrelated SSH entries.

`--sample-all` includes one local row and reports each configured SSH host once. Retain a `hosts` row's source, outcome and freshness as coverage. A result with exit 3 may still have useful samples, while exit 4 means none are usable and exit 2 is a configuration or usage error. Check reported errors and the versioned JSON document together.

Use a fresh `sample` to display metrics and preserve explicit units. Read network rates as bytes/s and memory, disk and swap fields as bytes before conversion. Omit null, absent, stale, disabled and explicitly unavailable values. Preserve genuine zeroes. An observation that has not produced its second CPU reading can be warming up. A failed host may retain a partial observation, so label both its usable fields and the failure. Compare hosts on matched workload windows and report when only one host or one sample is available.
