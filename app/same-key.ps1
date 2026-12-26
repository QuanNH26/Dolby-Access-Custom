# Whether an update file's signature was made with the private half of this public key (both as Tauri writes them).
param([string]$Signature, [string]$PublicKey)
function KeyId($text) {
  $lines = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($text.Trim())).Split("`n")
  [BitConverter]::ToString([Convert]::FromBase64String($lines[1].Trim()), 2, 8)
}
(KeyId $Signature) -eq (KeyId $PublicKey)
