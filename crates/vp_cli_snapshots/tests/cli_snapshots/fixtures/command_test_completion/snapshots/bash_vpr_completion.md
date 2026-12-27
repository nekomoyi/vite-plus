# bash_vpr_completion

## `vpt write-file web/package.json '{"name":"web","scripts":{"review-web":"vpt print web"}}'`


## `bash --noprofile --norc bash_vpr_completion.sh`

Complete vpr with the real Bash hook, including a cursor before later words

```
vpr review- -> no reply
vpr -C web review- -> review-web
vpr -Cweb review- -> review-web
vpr -C=web review- -> review-web
vpr -C we -> web/
vpr -C=we -> web/
vpr build -- -C web -> web/
vpr -C ~/web review- -> no reply
vpr -C ./~/web review- -> no reply
vpr -C ./#web review- -> no reply
vpr -C "web" review- -> review-web
vpr "-C=web" review- -> review-web
vpr -C=web review- -> review-web
```
