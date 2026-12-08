# Assets

## Ícone (`raven.svg`)

O corvo é o "Bird 81" do SVG Repo, recolorido para a paleta Sangue (corpo preto, asa vinho,
bico cor de osso e olho vermelho). As 5 paletas comparadas antes da escolha estão em `opcoes/`.

- Origem: <https://www.svgrepo.com/svg/232033/bird> (coleção "Animals 22")
- Licença: [SVG Repo License](https://www.svgrepo.com/page/licensing/#SVG%20Repo)
  - uso comercial permitido, só não pode revender o ícone como ele é
  - pode modificar ("remix"), e a versão modificada pode ser distribuída sob qualquer licença
  - atribuição não é obrigatória, mas está no README do projeto
  - não pode redistribuir o arquivo original sem modificação: por isso ele não está no
    repositório (`raven-svgrepo-com.svg` fica no `.gitignore`)
- A página não informa o autor original do desenho.

Os ícones do app (`app/src-tauri/icons/`) saem deste SVG:

```sh
magick -background none -density 600 assets/raven.svg -resize 920x920 -gravity center -extent 1024x1024 icon.png
dev rust bash -c "cd app && npx tauri icon ../icon.png"
rm -rf icon.png app/src-tauri/icons/android app/src-tauri/icons/ios
```
