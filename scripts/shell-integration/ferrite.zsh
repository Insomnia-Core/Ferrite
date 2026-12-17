# Source from .zshrc to enable Ferrite prompt navigation.
if [[ $TERM_PROGRAM == Ferrite ]]; then
    autoload -Uz add-zsh-hook
    _ferrite_prompt_mark() {
        printf '\033]133;A\007'
    }
    add-zsh-hook precmd _ferrite_prompt_mark
fi
