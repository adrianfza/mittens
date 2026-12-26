# Written by mittens, and written again if changed. Your own zsh files are loaded as usual.
if [[ -n ${MITTENS_ZDOTDIR+x} ]]; then
  ZDOTDIR=$MITTENS_ZDOTDIR
  unset MITTENS_ZDOTDIR
else
  unset ZDOTDIR
fi
if [[ -r ${ZDOTDIR:-$HOME}/.zshenv ]]; then
  source "${ZDOTDIR:-$HOME}/.zshenv"
fi

if [[ -o interactive ]]; then
  __mittens_git_branch() {
    emulate -L zsh
    local d=$PWD g line server
    typeset -g __mittens_branch=
    while [[ -n $d ]]; do
      [[ -e $d/.git ]] && break
      d=${d%/*}
    done
    [[ -n $d ]] || return 0
    g=$d/.git
    if [[ -f $g ]]; then
      IFS= read -r line 2>/dev/null < $g || [[ -n $line ]] || return 0
      [[ $line == 'gitdir: '* ]] || return 0
      g=${line#gitdir: }
      g=${g//\\//}
      if [[ $g == //* ]]; then
        server=${g#//}
        [[ $d/ == //${server%%/*}/* ]] || return 0
      elif [[ $g != /* && $g != [A-Za-z]:* ]]; then
        g=$d/$g
      fi
    fi
    line=
    IFS= read -r line 2>/dev/null < $g/HEAD || [[ -n $line ]] || return 0
    case $line in
      'ref: refs/heads/'*) __mittens_branch=${line#ref: refs/heads/} ;;
      'ref: '*) __mittens_branch=${line#ref: } ;;
      *)
        [[ $line =~ '^[0-9a-f]{40}([0-9a-f]{24})?$' ]] || return 0
        __mittens_branch=@${line[1,7]}
        ;;
    esac
    __mittens_branch=${__mittens_branch//[[:cntrl:]]/?}
    if (( ${#__mittens_branch} > 48 )); then
      __mittens_branch=${__mittens_branch[1,47]}$'\u2026'
    fi
  }

  __mittens_prompt_hook() {
    emulate -L zsh
    if [[ -z $__mittens_prompt_ready ]]; then
      typeset -g __mittens_prompt_ready=1
      if [[ $PROMPT$RPROMPT != *(git|vcs_info|starship|p9k)* &&
            $PROMPT =~ '^(.*%-?[0-9]*[~/dcC.])(.*)$' ]]; then
        local head=$match[1] tail=$match[2]
        if [[ $tail != $'\a'* && $tail != '\a'* ]]; then
          typeset -g PROMPT="$head%(9V. %F{cyan}%9v%f.)$tail"
        fi
      fi
    fi
    psvar[9]=
    __mittens_git_branch
    [[ -n $__mittens_branch ]] || return 0
    local icons=${(g::)MITTENS_GIT_ICONS}
    psvar[9]="${icons:+$icons }$__mittens_branch"
  }

  typeset -ga precmd_functions
  precmd_functions+=(__mittens_prompt_hook)
fi
