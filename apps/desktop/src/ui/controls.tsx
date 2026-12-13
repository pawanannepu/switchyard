// Buttons and form controls on native elements (spec 0006, AC-4, AC-5).

import {
  forwardRef,
  useId,
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  type SelectHTMLAttributes,
  type TextareaHTMLAttributes,
} from "react";

export type ButtonVariant = "default" | "primary" | "danger" | "ghost";

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: "sm" | "md" | "lg";
  icon?: ReactNode;
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = "default", size = "md", icon, className, children, type = "button", ...rest },
  ref,
) {
  return (
    <button
      ref={ref}
      type={type}
      className={`sy-button${className ? ` ${className}` : ""}`}
      data-variant={variant}
      data-size={size}
      {...rest}
    >
      {icon}
      {children}
    </button>
  );
});

export interface IconButtonProps extends Omit<ButtonProps, "children" | "aria-label"> {
  /** The accessible name, also shown as the tooltip. */
  label: string;
  icon: ReactNode;
}

export const IconButton = forwardRef<HTMLButtonElement, IconButtonProps>(function IconButton(
  { label, icon, variant = "ghost", className, ...rest },
  ref,
) {
  return (
    <Button
      ref={ref}
      variant={variant}
      aria-label={label}
      title={label}
      className={`sy-icon-button${className ? ` ${className}` : ""}`}
      icon={icon}
      {...rest}
    />
  );
});

interface FieldFrame {
  label: string;
  hint?: string | undefined;
  error?: string | null | undefined;
  /** Hide the label visually but keep it for screen readers. */
  hideLabel?: boolean;
}

function Frame({ id, label, hint, error, hideLabel, children }: FieldFrame & { id: string; children: ReactNode }) {
  return (
    <div className="sy-field">
      <label htmlFor={id} className={hideLabel ? "sy-visually-hidden" : "sy-field-label"}>
        {label}
      </label>
      {children}
      {hint && (
        <p id={`${id}-hint`} className="sy-field-hint">
          {hint}
        </p>
      )}
      {error && (
        <p id={`${id}-error`} className="sy-field-error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

function describedBy(id: string, hint?: string, error?: string | null): string | undefined {
  const ids = [hint ? `${id}-hint` : null, error ? `${id}-error` : null].filter(Boolean);
  return ids.length > 0 ? ids.join(" ") : undefined;
}

export type TextFieldProps = FieldFrame & Omit<InputHTMLAttributes<HTMLInputElement>, "id">;

export const TextField = forwardRef<HTMLInputElement, TextFieldProps>(function TextField(
  { label, hint, error, hideLabel, className, ...rest },
  ref,
) {
  const id = useId();
  const described = describedBy(id, hint, error);
  return (
    <Frame id={id} label={label} hint={hint} error={error} hideLabel={hideLabel ?? false}>
      <input
        ref={ref}
        id={id}
        className={`sy-input${className ? ` ${className}` : ""}`}
        aria-invalid={error ? true : undefined}
        {...(described ? { "aria-describedby": described } : {})}
        {...rest}
      />
    </Frame>
  );
});

export type TextAreaProps = FieldFrame & Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "id">;

export const TextArea = forwardRef<HTMLTextAreaElement, TextAreaProps>(function TextArea(
  { label, hint, error, hideLabel, className, ...rest },
  ref,
) {
  const id = useId();
  const described = describedBy(id, hint, error);
  return (
    <Frame id={id} label={label} hint={hint} error={error} hideLabel={hideLabel ?? false}>
      <textarea
        ref={ref}
        id={id}
        className={`sy-textarea${className ? ` ${className}` : ""}`}
        aria-invalid={error ? true : undefined}
        {...(described ? { "aria-describedby": described } : {})}
        {...rest}
      />
    </Frame>
  );
});

export interface SelectOption {
  value: string;
  label: string;
  disabled?: boolean;
}

/** The menu alone, for a place that names it with a label of its own. */
export const SelectControl = forwardRef<
  HTMLSelectElement,
  SelectHTMLAttributes<HTMLSelectElement> & { options: readonly SelectOption[] }
>(function SelectControl({ options, className, ...rest }, ref) {
  return (
    <select ref={ref} className={`sy-select${className ? ` ${className}` : ""}`} {...rest}>
      {options.map((o) => (
        <option key={o.value} value={o.value} disabled={o.disabled ?? false}>
          {o.label}
        </option>
      ))}
    </select>
  );
});

export type SelectProps = FieldFrame &
  Omit<SelectHTMLAttributes<HTMLSelectElement>, "id"> & { options: readonly SelectOption[] };

export const Select = forwardRef<HTMLSelectElement, SelectProps>(function Select(
  { label, hint, error, hideLabel, options, className, ...rest },
  ref,
) {
  const id = useId();
  const described = describedBy(id, hint, error);
  return (
    <Frame id={id} label={label} hint={hint} error={error} hideLabel={hideLabel ?? false}>
      <SelectControl
        ref={ref}
        id={id}
        options={options}
        {...(className ? { className } : {})}
        {...(described ? { "aria-describedby": described } : {})}
        {...rest}
      />
    </Frame>
  );
});

export interface CheckboxProps extends Omit<InputHTMLAttributes<HTMLInputElement>, "type"> {
  label: ReactNode;
}

export function Checkbox({ label, className, ...rest }: CheckboxProps) {
  return (
    <label className={`sy-check${className ? ` ${className}` : ""}`}>
      <input type="checkbox" {...rest} />
      <span>{label}</span>
    </label>
  );
}

export interface SwitchProps {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  /** Show the label text beside the switch (default true). */
  showLabel?: boolean;
  /** Given when a label elsewhere points at it. */
  id?: string;
}

/** A toggle with role switch. Space and Enter flip it, like a button. */
export function Switch({ label, checked, onChange, disabled = false, showLabel = true, id }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      id={id}
      aria-checked={checked}
      aria-label={showLabel || id !== undefined ? undefined : label}
      disabled={disabled}
      className="sy-switch"
      onClick={() => {
        onChange(!checked);
      }}
    >
      <span className="sy-switch-track" aria-hidden="true" />
      {showLabel && <span>{label}</span>}
    </button>
  );
}
