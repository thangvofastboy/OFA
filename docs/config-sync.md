# Syncing company files with Supabase

OFA can keep the company files (`<config dir>/herdr/companies/*.toml`) in a
Supabase table, so a second machine gets the same companies. It is by hand and
opt-in: nothing syncs on its own, and the window that pushes or pulls first
shows what it will send or replace and waits for you.

## What is synced, and what never is

Only company files. Never tokens, pairing data, `config-gpui.toml`, Herdr's own
settings, lessons, or the ledger. Company files name environment variables and
never hold their values; a file that contains something shaped like a
credential (`ghp_`, `sk-ant-`, `lin_api_`, a PEM header, and similar) is
refused on push and on pull.

## Setup

1. In Supabase's SQL editor, create the table and turn on row level security:

   ```sql
   create table ofa_company_files (
     slug text primary key,
     content text not null,
     updated_at timestamptz not null default now()
   );
   alter table ofa_company_files enable row level security;
   -- Allow your own key to read and write. With the service role key, RLS is
   -- bypassed; with an anon key, add a policy that fits how you sign in.
   ```

2. Put the address and key in the environment OFA starts with:

   ```sh
   export OFA_SUPABASE_URL=https://<project>.supabase.co
   export OFA_SUPABASE_KEY=<key>
   ```

   They are read from the environment each time and never saved. The address
   must be `https` (plain `http` only for `localhost`, for a local Supabase),
   and the key goes only to that address.

3. `ofa sync` says whether it is set up (it never prints the key or touches the
   network). `ofa sync open` opens the sync window.

## Push and pull

- **Push** lists the files it will send and the address, and sends on Confirm.
  A file with the same name in the table is replaced.
- **Pull** reads the table and shows, per file, whether it is new, the same, or
  replaces yours. On Confirm every file must pass first: a usable slug (not
  `default`), a valid company file, no secrets. If one fails, nothing is
  written. A file that replaces yours is first copied to `<slug>.toml.bak`.

There is no automatic merge and no conflict handling: the table holds the last
push, and a pull takes it whole, file by file.
