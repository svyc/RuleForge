# Política de segurança

## Reportar uma vulnerabilidade

Não abra issue pública para vulnerabilidades ou falhas que possam expor regras, datasets, credenciais ou hosts de produção.

Use o formulário privado de **Security Advisories** do GitHub:

1. Abra a aba **Security** do repositório.
2. Selecione **Report a vulnerability**.
3. Inclua versão/commit, ambiente de reprodução, impacto, passos mínimos e uma prova de conceito somente sintética.

Não envie dados reais de telemetria, credenciais, tokens, IPs privados ou eventos do ambiente. Se houver incerteza sobre dados sensíveis, remova-os antes de anexar.

## Tratamento

O mantenedor confirmará o recebimento, avaliará severidade e mantainerá a comunicação pelo advisory privado. Correções podem usar fork temporário privado do GitHub até a divulgação coordenada.

## Divulgação responsável

- permita tempo razoável para correção antes da divulgação pública;
- não explore o problema além da prova necessária;
- não acesse dados que não sejam seus;
- não faça degradação de disponibilidade ou interferência em serviços;
- marque claramente dados sintéticos ou anonimizados.

## Escopo de suporte

O código local de `main` e releases marcadas em GitHub são o foco de relatório. Regras e datasets externos são dados de entrada, não componentes distribuídos pelo projeto.

## Riscos conhecidos

- `cargo audit` pode sinalizar `chrono` transitivo do RSigma pinado em `=0.28.0`; a exceção está registrada em `deny.toml` e `DECISIONS.md`.
- Saídas podem conter nomes de campos e IDs de eventos definidos pelo usuário. Revise o compartilhamento antes de publicar artefatos.
